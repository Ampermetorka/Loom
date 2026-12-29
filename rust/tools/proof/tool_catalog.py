import argparse
import json
from pathlib import Path
import subprocess


def catalog(swift):
    tools = json.loads(subprocess.check_output([swift,"tools"]))
    result = []
    for tool in tools:
        schema = tool["input_schema"]
        result.append(dict(name=tool["name"], description=tool["description"],
                           parameters=[[key,v["type"],v["description"]] for key,v in schema["properties"].items()],
                           required=schema["required"]))
    return result


if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument("swift")
    path=Path(__file__).resolve().parent.parent/"resources"/"agent.json"
    expected=json.loads(path.read_text().replace("{exampleScreenID}", "app.settings"))
    for item in expected:
        item["parameters"].sort(key=lambda parameter: parameter[0])
    if catalog(p.parse_args().swift)!=expected:
        raise SystemExit("The host schemas differ from the Rust agent catalog")
