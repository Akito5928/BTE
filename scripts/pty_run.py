import os, pty, sys, time, select, struct, fcntl, termios, re, signal, json
def run(args, keys, total, rows=24, cols=80, env_extra=None):
    pid, fd = pty.fork()
    if pid == 0:
        env = dict(os.environ, TERM='xterm-256color', COLORTERM='truecolor', XDG_CONFIG_HOME='/tmp/xdg_pty')
        env.update(env_extra or {})
        os.execvpe(args[0], args, env)
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack('HHHH', rows, cols, 0, 0))
    out = b''; start = time.time(); keys = list(keys); status = None
    while True:
        now = time.time() - start
        while keys and keys[0][0] <= now:
            t, k = keys.pop(0)
            if isinstance(k, tuple) and k[0] == 'resize':
                fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack('HHHH', k[1], k[2], 0, 0)); os.kill(pid, signal.SIGWINCH)
            elif isinstance(k, tuple) and k[0] == 'signal':
                os.kill(pid, k[1])
            else:
                os.write(fd, k)
        r, _, _ = select.select([fd], [], [], 0.02)
        if r:
            try:
                d = os.read(fd, 65536)
                if not d: break
                out += d
            except OSError: break
        try:
            p, st = os.waitpid(pid, os.WNOHANG)
            if p: status = st; 
        except ChildProcessError: pass
        if status is not None and not r: break
        if now > total:
            os.kill(pid, signal.SIGKILL); os.waitpid(pid, 0); status = 'KILLED'; break
    if status is None:
        _, status = os.waitpid(pid, 0)
    code = os.waitstatus_to_exitcode(status) if isinstance(status, int) else status
    return out, code, time.time() - start
def summarize(out, code, dur):
    txt = out.decode('utf-8', 'replace')
    plain = re.sub(r'\x1b\[[0-9;?]*[A-Za-z]', '', txt)
    st = re.findall(r'[>|]+ \d\d:\d\d / [\d:-]+[^\x1b]*', txt)
    return dict(exit=code, seconds=round(dur,2), bytes=len(out),
        alt_enter='\x1b[?1049h' in txt, alt_leave='\x1b[?1049l' in txt,
        cursor_hide='\x1b[?25l' in txt, cursor_show='\x1b[?25h' in txt,
        last_status=(st[-1].strip() if st else None), n_status=len(st),
        ends_with_restore=txt.rstrip().endswith('\x1b[?1049l') or txt.rstrip().endswith('\x1b[?25h'))
