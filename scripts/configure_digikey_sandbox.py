#!/usr/bin/env python3
"""Store the developer's DigiKey application in their Linux desktop wallet."""
import argparse
import getpass
import json
import shutil
import subprocess
import sys


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--production", action="store_true", help="configure the separate production wallet entry")
    env = "production" if parser.parse_args().production else "sandbox"
    tool = shutil.which("secret-tool")
    if not tool:
        sys.exit("Install secret-tool to save credentials in the Linux wallet.")
    if not sys.stdin.isatty():
        sys.exit("Run this command in an interactive terminal.")
    client = getpass.getpass(f"DigiKey {env} client ID: ").strip()
    secret = getpass.getpass(f"DigiKey {env} client secret: ").strip()
    if not client or not secret:
        sys.exit("Both values are required. Wallet entry unchanged.")
    subprocess.run(
        [tool, "store", f"--label=Copperfold — DigiKey {env}",
         "application", "org.copperfold.Copperfold", "service", f"digikey-product-information-{env}"],
        input=json.dumps({"client_id": client, "client_secret": secret}),
        text=True,
        check=True,
    )
    print(f"Saved the DigiKey {env} wallet entry.")


if __name__ == "__main__":
    main()
