#!/usr/bin/env bash
# Probe Product Information using the Copperfold sandbox entry in the Linux wallet.
set -euo pipefail

api=https://sandbox-api.digikey.com
if ! credentials=$(secret-tool lookup application org.copperfold.Copperfold service digikey-product-information-sandbox); then
    echo "Could not read the Copperfold sandbox credentials from the Linux wallet." >&2
    exit 1
fi

client_id=$(jq -er '.client_id | strings | select(length > 0)' <<< "$credentials")
token=$(jq -jr '@uri "grant_type=client_credentials&client_id=\(.client_id)&client_secret=\(.client_secret)"' <<< "$credentials" |
    curl --disable --silent --show-error --fail --max-time 20 --data-binary @- "$api/v1/oauth2/token" |
    jq -er '.access_token | strings | select(length > 0)')

printf 'Authorization: Bearer %s\nX-DIGIKEY-Client-Id: %s\n' "$token" "$client_id" |
    curl --disable --silent --show-error --fail --max-time 20 --header @- --output /dev/null \
        --write-out 'ProductDetails: HTTP %{http_code}\n' "$api/products/v4/search/P5555-ND/productdetails"
