"""A stand-in for the Mistral chat API, for the acceptance test of Mistral Vibe.

It answers each chat request with the next step of the file SCRIPT. A step is
{"text": ..., "calls": [{"name": ..., "args": {...}}]}. The text of each request is kept in
SEEN, so the test can read what the model was given.
"""
import json
import os
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

STEPS = json.load(open(os.environ["SCRIPT"]))
LOCK = threading.Lock()
TAKEN = [0]


class Api(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def answer(self, status, body, kind="application/json"):
        self.send_response(status)
        self.send_header("content-type", kind)
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        self.answer(404, b"{}")

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers.get("content-length", 0))) or b"{}")
        if "chat/completions" not in self.path:
            return self.answer(404, b"{}")
        with LOCK:
            step = STEPS[min(TAKEN[0], len(STEPS) - 1)]
            TAKEN[0] += 1
            number = TAKEN[0]
            with open(os.environ["SEEN"], "a") as seen:
                kept = {key: body.get(key) for key in ("model", "reasoning_effort", "messages")}
                kept["authorized"] = self.headers.get("authorization", "") != ""
                seen.write(json.dumps(kept) + "\n")
        delta = {"role": "assistant", "content": step.get("text", "")}
        calls = step.get("calls", [])
        if calls:
            delta["tool_calls"] = [
                {
                    "id": f"call{number:04d}{at}",
                    "index": at,
                    "type": "function",
                    "function": {"name": call["name"], "arguments": json.dumps(call["args"])},
                }
                for at, call in enumerate(calls)
            ]
        head = {"id": f"c{number}", "object": "chat.completion.chunk", "created": 1}
        head["model"] = body.get("model")
        end = {"index": 0, "delta": {"content": ""}, "finish_reason": "tool_calls" if calls else "stop"}
        usage = {"prompt_tokens": 100, "completion_tokens": 10, "total_tokens": 110}
        chunks = [
            {**head, "choices": [{"index": 0, "delta": delta, "finish_reason": None}]},
            {**head, "choices": [end], "usage": usage},
        ]
        text = "".join(f"data: {json.dumps(chunk)}\n\n" for chunk in chunks) + "data: [DONE]\n\n"
        self.answer(200, text.encode(), "text/event-stream")


ThreadingHTTPServer(("127.0.0.1", 9999), Api).serve_forever()
