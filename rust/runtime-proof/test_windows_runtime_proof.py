import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from replay import host_environment


class Replay(unittest.TestCase):
    def test_mock_titles_use_utf8_under_a_non_utf8_locale(self):
        read_text = Path.read_text

        def read_with_cp1251_default(path, encoding=None):
            return read_text(path, encoding=encoding or "cp1251")

        with tempfile.TemporaryDirectory() as folder:
            bundle = Path(folder)
            titles = ["Caf\u00e9"]
            data = {"state": {"chats": [{"title": "ASCII"}, {"title": titles[0]}]}}
            (bundle / "page.mock.json").write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
            swift = bundle / "recorder"
            with patch.object(Path, "read_text", new=read_with_cp1251_default), patch("replay.subprocess.run") as run:
                env = host_environment(swift, bundle, bundle)

            titles_path = bundle / "titles.json"
            self.assertEqual(run.call_args.args, ([swift, "clusters", titles_path],))
            self.assertEqual(json.loads(titles_path.read_bytes()), titles)
            self.assertEqual(env["LOOM_PROOF_CLUSTERS"], str(bundle / "clusters"))
