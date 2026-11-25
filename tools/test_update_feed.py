"""python -m unittest discover tools"""

import base64
import copy
import os
import unittest

import update_feed as u

FIXTURES = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "app", "src-tauri", "tests", "fixtures")
DOWNLOADS = "https://github.com/jasonswrench-beep/prism_statistics/releases/download/"


def read(name):
    with open(os.path.join(FIXTURES, name), encoding="utf-8") as f:
        return f.read().strip()


PUB = read("update-named.pub")
FEED = {"version": "9.9.9", "platforms": {"windows-x86_64": {"signature": read("update-named.sig"), "url": DOWNLOADS + "v9.9.9/PrismStatistics_9.9.9_x64-setup.exe"}}}


def changed(**entry):
    feed = copy.deepcopy(FEED)
    feed["version"] = entry.pop("version", feed["version"])
    feed["platforms"]["windows-x86_64"].update(entry)
    return feed


class UpdateFeed(unittest.TestCase):
    def refused(self, feed, why, building="9.10.0", pub=PUB):
        with self.assertRaisesRegex(u.FeedError, why):
            u.check_previous(feed, building, pub, DOWNLOADS)

    def test_rfc_8032_vector(self):
        key = bytes.fromhex("3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c")
        sig = bytes.fromhex("92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00")
        self.assertTrue(u.ed25519_verifies(key, b"\x72", sig))
        self.assertFalse(u.ed25519_verifies(key, b"\x73", sig))
        self.assertFalse(u.ed25519_verifies(key, b"\x72", sig[:32] + (int.from_bytes(sig[32:], "little") + u.L).to_bytes(32, "little")))

    def test_a_signed_older_feed_passes(self):
        u.check_previous(FEED, "9.9.10", PUB, DOWNLOADS)
        u.check_previous(FEED, "10.0.0", PUB, DOWNLOADS)

    def test_the_same_or_a_newer_version_is_refused(self):
        for building in ("9.9.9", "9.9.8", "0.2.3"):
            self.refused(FEED, "not older", building)
        self.refused(changed(version="latest"), "not a release number")

    def test_a_tampered_feed_is_refused(self):
        self.refused(changed(version="9.9.8"), "signature is for PrismStatistics_9.9.9")
        self.refused(changed(url="https://example.org/PrismStatistics_9.9.9_x64-setup.exe"), "own release")
        text = base64.b64decode(FEED["platforms"]["windows-x86_64"]["signature"]).decode()
        edited = base64.b64encode(text.replace("_9.9.9_", "_9.9.8_").encode()).decode()
        self.refused(changed(version="9.9.8", signature=edited, url=DOWNLOADS + "v9.9.8/PrismStatistics_9.9.8_x64-setup.exe"), "not the update key's")
        self.refused(FEED, "another key", pub=read("update-other.pub"))
        for bad in ("", "not base64!", base64.b64encode(b"one line").decode(), None):
            self.refused(changed(signature=bad), "can't be read")
        self.refused({"version": "9.9.8"}, "has no")
        self.refused([], "has no")


if __name__ == "__main__":
    unittest.main()
