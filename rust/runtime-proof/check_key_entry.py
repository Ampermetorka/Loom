from pathlib import Path
import sys
import tempfile

from check_resize import record, replay

PAGE = '''VStack {
    KeyEntry(text: "123", selection: 3).accessibility("Amount", value: "In stars", help: "Type here").id("amount")
    KeyEntry(text: "Ann", selection: 3).accessibility("Name", value: "", help: "Type here").id("name")
}
'''


def check(swift, rust):
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        record(swift, root, PAGE, (240, 136), [])
        replay(swift, rust, root, 1)


if __name__ == "__main__":
    check(*(Path(arg).resolve() for arg in sys.argv[1:]))
