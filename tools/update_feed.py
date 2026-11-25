"""Checks an update feed (latest.json) against the public half of the update key, without downloading the installer.

A feed's signature block holds two signatures: one over the installer, and one over that first signature together with
its trusted comment, which names the file that was signed. The second is checked here, so a feed passes only if the
maintainer's key made it, for a file named for the version the feed announces, at that version's own release address.
(The installer itself is checked against the first signature by the program, before it runs.) Standard library only.
"""

import base64
import hashlib

P = 2**255 - 19
L = 2**252 + 27742317777372353535851937790883648493
D = -121665 * pow(121666, P - 2, P) % P
I = pow(2, (P - 1) // 4, P)


class FeedError(Exception):
    pass


def _add(a, b):
    (x1, y1, z1, t1), (x2, y2, z2, t2) = a, b
    m, n, c, d = (y1 - x1) * (y2 - x2) % P, (y1 + x1) * (y2 + x2) % P, 2 * t1 * t2 * D % P, 2 * z1 * z2 % P
    e, f, g, h = n - m, d - c, d + c, n + m
    return e * f % P, g * h % P, f * g % P, e * h % P


def _times(k, p):
    out = (0, 1, 1, 0)
    while k:
        if k & 1:
            out = _add(out, p)
        p = _add(p, p)
        k >>= 1
    return out


def _point(raw):
    y = int.from_bytes(raw, "little")
    sign, y = y >> 255, y & (2**255 - 1)
    if y >= P:
        return None
    xx = (y * y - 1) * pow(D * y * y + 1, P - 2, P) % P
    x = pow(xx, (P + 3) // 8, P)
    if (x * x - xx) % P:
        x = x * I % P
    if (x * x - xx) % P or (x == 0 and sign):
        return None
    if x & 1 != sign:
        x = P - x
    return x, y, 1, x * y % P


BASE = _point((4 * pow(5, P - 2, P) % P).to_bytes(32, "little"))


def ed25519_verifies(public, message, signature):
    """RFC 8032 verification."""
    if len(public) != 32 or len(signature) != 64:
        return False
    a, r, s = _point(public), _point(signature[:32]), int.from_bytes(signature[32:], "little")
    if a is None or r is None or s >= L:
        return False
    k = int.from_bytes(hashlib.sha512(signature[:32] + public + message).digest(), "little") % L
    left, right = _times(s, BASE), _add(r, _times(k, a))
    return (left[0] * right[2] - right[0] * left[2]) % P == 0 and (left[1] * right[2] - right[1] * left[2]) % P == 0


def _lines(block, what):
    try:
        return base64.b64decode(block.strip(), validate=True).decode("utf-8").splitlines()
    except (ValueError, AttributeError) as e:
        raise FeedError(f"its {what} can't be read ({e})")


def signed_name(signature, pubkey):
    """The file name in a signature's trusted comment, once the key's signature over it is checked."""
    try:
        key = base64.b64decode(_lines(pubkey, "public key")[1], validate=True)
        lines = _lines(signature, "signature")
        sig, comment, over = base64.b64decode(lines[1], validate=True), lines[2], base64.b64decode(lines[3], validate=True)
    except (IndexError, ValueError) as e:
        raise FeedError(f"its signature can't be read ({e})")
    prefix = "trusted comment: "
    if len(key) != 42 or len(sig) != 74 or not comment.startswith(prefix):
        raise FeedError("its signature can't be read")
    if sig[2:10] != key[2:10]:
        raise FeedError("it was signed with another key")
    comment = comment[len(prefix):]
    if not ed25519_verifies(key[10:], sig[10:] + comment.encode("utf-8"), over):
        raise FeedError("its signature is not the update key's")
    for part in comment.split("\t"):
        if part.startswith("file:"):
            return part[len("file:"):].strip()
    raise FeedError("its signature doesn't name a file")


def _number(version):
    try:
        parts = tuple(int(p) for p in version.split("."))
    except (ValueError, AttributeError):
        parts = ()
    if len(parts) != 3:
        raise FeedError(f"its version {version!r} is not a release number")
    return parts


def check_previous(feed, building, pubkey, downloads):
    """Stops (FeedError) unless `feed` is the signed feed of a version older than `building`."""
    try:
        version, entry = feed["version"], feed["platforms"]["windows-x86_64"]
        signature, url = entry["signature"], entry["url"]
    except (KeyError, TypeError):
        raise FeedError("it has no version, signature or download address")
    if _number(version) >= _number(building):
        raise FeedError(f"it announces {version}, which is not older than {building}")
    name = f"PrismStatistics_{version}_x64-setup.exe"
    signed = signed_name(signature, pubkey)
    if signed != name:
        raise FeedError(f"it announces {version}, but its signature is for {signed}")
    if url != f"{downloads}v{version}/{name}":
        raise FeedError(f"its download address is not version {version}'s own release ({url})")
