import base64
import gzip
from pathlib import Path
import runpy
import subprocess
import struct
import sys
import tempfile
import unittest
from unittest.mock import patch


class ReplayTests(unittest.TestCase):
    def test_empty_map_and_external_tileset_fields_survive_replay(self):
        script = Path(__file__).with_name('compare.py')
        tilemap = base64.b64encode(b'{"width":1,"height":1,"tilewidth":1,"tileheight":1,'
                                   b'"tilesets":[{"firstgid":1,"source":"../tiles/a.tsj"}]}')
        asset = base64.b64encode(b'{"tilewidth":1,"tileheight":1}')
        rows = [tilemap, tilemap + b' ', b' ' + asset, tilemap + b' ' + asset]
        expected = b'\n'.join(rows) + b'\n'
        with tempfile.TemporaryDirectory() as out:
            replay = Path(out) / 'maps.gz'
            replay.write_bytes(gzip.compress(b'\r\n'.join(rows)))
            swift = b'AQ==\n' * len(rows)
            rust = (struct.pack('<Q', 1) + b'\x01') * len(rows)
            saved = Path(out) / 'saved.gz'
            with patch.object(sys, 'argv', [str(script), out, '--replay', str(replay), '--save-inputs', str(saved)]), \
                    patch('subprocess.check_output', side_effect=[swift, rust]) as drivers:
                runpy.run_path(str(script), run_name='__main__')
            self.assertEqual(gzip.decompress(saved.read_bytes()), expected)
            self.assertEqual([call.kwargs['input'] for call in drivers.call_args_list], [expected] * 2)

    def run_replay(self, replay, *args):
        script = Path(__file__).with_name('compare.py')
        return subprocess.run([sys.executable, '-B', script, replay.parent, '--replay', replay, *args],
                              capture_output=True, text=True)

    def test_saving_over_the_replay_archive_is_refused(self):
        self.check_archive_collision(None)

    def test_saving_through_a_hard_link_is_refused(self):
        self.check_archive_collision('hardlink_to')

    def test_saving_through_a_symlink_is_refused(self):
        self.check_archive_collision('symlink_to')

    def check_archive_collision(self, link):
        with tempfile.TemporaryDirectory() as out:
            replay = Path(out) / 'maps.gz'
            original = gzip.compress(b'e30=\ne30=\n')
            replay.write_bytes(original)
            saved = replay
            if link:
                saved = Path(out) / 'saved.gz'
                try:
                    getattr(saved, link)(replay)
                except (NotImplementedError, OSError) as error:
                    self.skipTest(f'{link} unavailable: {error}')
            result = self.run_replay(replay, '--save-inputs', saved)
            self.assertEqual(replay.read_bytes(), original)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('same file', result.stderr)

    def test_missing_replay_is_not_created_by_save(self):
        with tempfile.TemporaryDirectory() as out:
            replay = Path(out) / 'missing.gz'
            result = self.run_replay(replay, '--save-inputs', replay)
            self.assertFalse(replay.exists())
            self.assertNotEqual(result.returncode, 0)

    def test_no_cases_is_not_success(self):
        with tempfile.TemporaryDirectory() as out:
            replay = Path(out) / 'empty.gz'
            replay.write_bytes(gzip.compress(b''))
            result = self.run_replay(replay)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('no cases compared', result.stderr)
            self.assertNotIn('zero differences', result.stdout)


if __name__ == '__main__':
    unittest.main()
