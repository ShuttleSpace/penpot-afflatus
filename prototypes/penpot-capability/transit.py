"""Minimal transit+json reader for the Penpot RPC subset (maps, vectors, keywords, uuids)."""
from __future__ import annotations

def _decode_scalar(v):
    if isinstance(v, str):
        if v.startswith("~:"):
            return v[2:]
        if v.startswith("~u"):
            return v[2:]
        if v.startswith("~"):
            return v[1:]
        return v
    return v

def decode(v):
    if isinstance(v, str):
        return _decode_scalar(v)
    if isinstance(v, list):
        if v and v[0] == "^ ":
            body = v[1:]
            if len(body) >= 2 and isinstance(body[0], str) and body[0].startswith("~#"):
                return decode(body[1])
            if len(body) % 2:
                raise ValueError(f"transit map with odd element count: {v[:6]}")
            return {_decode_scalar(k): decode(val) for k, val in zip(body[0::2], body[1::2])}
        return [decode(x) for x in v]
    if isinstance(v, dict):
        return {k: decode(val) for k, val in v.items()}
    return v
