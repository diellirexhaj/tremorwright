# Builds the program and puts it with all licences into dist/tremorwright-windows-x64.zip.
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
# Built for a named target, so that these flags do not disturb the usual build: no paths of this
# computer inside the programs, and no need for the runtime of Visual C++ on the other one.
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$HOME\.cargo" }
$sysroot = rustc --print sysroot
$before = $env:CARGO_ENCODED_RUSTFLAGS
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "-Ctarget-feature=+crt-static"
    "--remap-path-prefix=$cargo\registry\src=crates"
    "--remap-path-prefix=$sysroot=rust"
    "--remap-path-prefix=$root=tremorwright"
    if ($env:CARGO_TARGET_DIR) { "--remap-path-prefix=$env:CARGO_TARGET_DIR=build" }
) -join [char]0x1f
$target = "x86_64-pc-windows-msvc"
# Cargo tells its progress as if it were an error. Only its exit code counts.
$ErrorActionPreference = "Continue"
cargo build -j 6 --release --locked -p tremorwright-app --target $target --manifest-path "$root/Cargo.toml"
$ErrorActionPreference = "Stop"
if ($LASTEXITCODE -ne 0) { throw "the build failed" }
$env:CARGO_ENCODED_RUSTFLAGS = $before
$built = if ($env:CARGO_TARGET_DIR) { "$env:CARGO_TARGET_DIR/$target/release" } else { "$root/target/$target/release" }
$folder = "$root/dist/tremorwright-windows-x64"
if (Test-Path $folder) { Remove-Item $folder -Recurse -Force }
New-Item -ItemType Directory -Force "$folder/licences" | Out-Null
Copy-Item "$built/tremorwright.exe", "$root/LICENSE" $folder
Copy-Item "$root/THIRD-PARTY.md" "$folder/licences"
$text = @'
Tremorwright 0.1.0

Start tremorwright.exe. An example is open already.
Then click "Open a film" and choose a film of a running machine from your phone.
The diagnosis was learned from simulated machines. It is a hint and not a safety check.
'@
Set-Content "$folder/README.txt" $text -Encoding utf8
$zip = "$folder.zip"
if (Test-Path $zip) { Remove-Item $zip }
# Compress-Archive writes backslashes into the names, which other systems do not understand.
& "$env:SystemRoot\System32\tar.exe" -a -c -f $zip -C "$root/dist" "tremorwright-windows-x64"
Get-Item $zip | Select-Object Name, Length
