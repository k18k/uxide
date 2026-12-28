"""What the test app talks to: requests, a web socket and a stream. Prints its address."""

import base64
import hashlib
import pathlib
import struct
import sys
import zlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


def png(color, side=40):
    def part(name, data):
        whole = name + data
        return struct.pack(">I", len(data)) + whole + struct.pack(">I", zlib.crc32(whole))

    rows = (b"\0" + bytes(color) * side) * side
    head = struct.pack(">IIBBBBB", side, side, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + part(b"IHDR", head) + part(b"IDAT", zlib.compress(rows)) + part(b"IEND", b"")


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def answer(self, body, status=200, kind="text/plain"):
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("X-Kind", "test")
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        if self.path == "/socket":
            return self.socket()
        if self.path == "/stream":
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.send_header("Connection", "close")
            self.end_headers()
            self.wfile.write("data: one\n\ndata: zażółć\n\n".encode())
            self.close_connection = True
            return None
        if self.path == "/hello":
            return self.answer(f"GET {self.headers.get('X-Name', '')} ".encode())
        if self.path == "/large":
            return self.answer(b"x" * 1_000_000)
        if self.path == "/dot.png":
            return self.answer(png((0, 128, 0)), kind="image/png")
        if self.path.startswith("/files/"):
            return self.part((pathlib.Path(__file__).parent / "files" / pathlib.Path(self.path).name).read_bytes())
        if self.path == "/page":
            return self.answer(b"<title>A page</title><p>Hello", kind="text/html")
        return self.answer(b"", 404)

    def part(self, body):
        """A film is asked for in parts."""
        kind = "video/mp4" if self.path.endswith(".mp4") else "image/" + self.path.rpartition(".")[2]
        first, _, last = self.headers.get("Range", "").removeprefix("bytes=").partition("-")
        first, last = int(first or 0), min(int(last or len(body) - 1), len(body) - 1)
        self.send_response(206 if "Range" in self.headers else 200)
        self.send_header("Content-Type", kind)
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Range", f"bytes {first}-{last}/{len(body)}")
        self.send_header("Content-Length", str(last + 1 - first))
        self.end_headers()
        self.wfile.write(body[first : last + 1])

    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        if self.path.startswith("/picture/"):
            (PICTURES / (pathlib.Path(self.path).name + ".png")).write_bytes(body)
            return self.answer(b"")
        if self.path == "/size":
            return self.answer(str(len(body)).encode())
        return self.answer(f"POST {self.headers.get('Content-Type')} ".encode() + body)

    def socket(self):
        """Sends back whatever comes."""
        key = self.headers["Sec-WebSocket-Key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
        self.send_response(101)
        self.send_header("Upgrade", "websocket")
        self.send_header("Connection", "Upgrade")
        self.send_header("Sec-WebSocket-Accept", base64.b64encode(hashlib.sha1(key.encode()).digest()).decode())
        self.end_headers()
        self.close_connection = True
        message, kind = b"", 0
        while head := self.rfile.read(2):
            opcode, size = head[0] & 15, head[1] & 127
            if size == 126:
                size = struct.unpack(">H", self.rfile.read(2))[0]
            elif size == 127:
                size = struct.unpack(">Q", self.rfile.read(8))[0]
            mask = self.rfile.read(4)
            data = self.rfile.read(size)
            data = bytes(byte ^ mask[at % 4] for at, byte in enumerate(data))
            if opcode == 8:
                return
            message, kind = message + data, opcode or kind
            if not head[0] & 128:
                continue
            length = len(message)
            if length < 126:
                size = bytes([length])
            elif length < 65536:
                size = b"\x7e" + struct.pack(">H", length)
            else:
                size = b"\x7f" + struct.pack(">Q", length)
            self.wfile.write(bytes([128 | kind]) + size + message)
            message = b""


PICTURES = pathlib.Path(sys.argv[1])
PICTURES.mkdir(parents=True, exist_ok=True)
server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
print(f"http://127.0.0.1:{server.server_port}", flush=True)
server.serve_forever()
