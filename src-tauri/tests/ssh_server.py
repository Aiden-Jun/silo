"""SSH server for Silo's live tests. Listens on 127.0.0.1:8932 only.

Login: silo / silo-test. Needs paramiko (pip install paramiko).
Commands: flood (20 MB of output), count N (reads N bytes, then reports the
terminal size), exit.
"""
import socket
import threading
import time

import paramiko

HOST_KEY = paramiko.ECDSAKey.generate()


class Server(paramiko.ServerInterface):
    def __init__(self):
        self.size = None

    def check_auth_password(self, username, password):
        ok = (username, password) == ("silo", "silo-test")
        return paramiko.AUTH_SUCCESSFUL if ok else paramiko.AUTH_FAILED

    def get_allowed_auths(self, username):
        return "password"

    def check_channel_request(self, kind, channel_id):
        return paramiko.OPEN_SUCCEEDED

    def check_channel_pty_request(self, channel, term, width, height, *_):
        self.size = (width, height)
        return True

    def check_channel_window_change_request(self, channel, width, height, *_):
        self.size = (width, height)
        return True

    def check_channel_env_request(self, channel, name, value):
        return True

    def check_channel_shell_request(self, channel):
        threading.Thread(target=shell, args=(self, channel), daemon=True).start()
        return True


def shell(server, channel):
    channel.sendall(b"silo test server\r\n$ ")
    pending = b""
    while True:
        data = channel.recv(65536)
        if not data:
            return
        pending += data
        while b"\r" in pending:
            line, pending = pending.split(b"\r", 1)
            channel.sendall(line + b"\r\n")
            command = line.decode().split()
            if command[:1] == ["flood"]:
                for _ in range(200):
                    channel.sendall("é".encode() * 50000)
                channel.sendall(b"END\r\n")
            elif command[:1] == ["count"]:
                expected = int(command[1])
                while len(pending) < expected:
                    pending += channel.recv(65536)
                pending = pending[expected:]
                time.sleep(0.5)  # Let the last resize arrive.
                channel.sendall(b"COUNTED %d size %dx%d\r\n" % (expected, *server.size))
            elif command[:1] == ["exit"]:
                channel.send_exit_status(0)
                channel.close()
                return
            channel.sendall(b"$ ")


def serve(connection):
    transport = paramiko.Transport(connection)
    transport.add_server_key(HOST_KEY)
    transport.start_server(server=Server())


if __name__ == "__main__":
    listener = socket.create_server(("127.0.0.1", 8932))
    print("listening on 127.0.0.1:8932", flush=True)
    while True:
        threading.Thread(target=serve, args=(listener.accept()[0],), daemon=True).start()
