#!/usr/bin/env python3
"""Store the developer's DigiKey sandbox application in their Linux desktop wallet."""
import getpass
import json
import shutil
import subprocess
import sys


def main():
    tool = shutil.which("secret-tool")
    if not tool:
        sys.exit("Install secret-tool or set DIGIKEY_CLIENT_ID and DIGIKEY_CLIENT_SECRET.")
    if not sys.stdin.isatty():
        sys.exit("Run this command in an interactive terminal.")
    client = getpass.getpass("Sandbox client ID: ").strip()
    secret = getpass.getpass("Sandbox client secret: ").strip()
    if not client or not secret:
        sys.exit("Both values are required. Wallet entry unchanged.")
    subprocess.run(
        [tool, "store", "--label=Copperfold — DigiKey sandbox",
         "application", "org.copperfold.Copperfold", "service", "digikey-product-information-sandbox"],
        input=json.dumps({"client_id": client, "client_secret": secret}),
        text=True,
        check=True,
    )
    print("Saved. Select DigiKey sandbox in Manufacturer Part Search.")


if __name__ == "__main__":
    main()
