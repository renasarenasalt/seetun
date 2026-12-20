# Live check of every bundled video provider that needs no key: search, then
# download one video. Needs the network.
$ErrorActionPreference = 'Continue'
foreach ($id in 'nasa-video', 'wikimedia-commons-video') {
    "== $id"
    cargo run -q -p seetun-core --example provider-check -- $id "nature" --download 2>&1 | ForEach-Object { "$_" }
}
# Pixabay needs a key: $env:SEETUN_KEY = '<your key>'; cargo run -p seetun-core --example provider-check -- pixabay-video ocean --download
