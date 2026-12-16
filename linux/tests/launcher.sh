#!/usr/bin/env bash
# Network-free launcher and installer checks. Never run a Windows program.
set -euo pipefail
scripts=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
package="$scratch/Vodka & Games"
game="$scratch/Title %1/game/game_scarlett_master.exe"
mkdir -p "$package"/{linux,shader-replace} "$(dirname -- "$game")" "$scratch/bin" "$scratch/Proton"
cp "$scripts"/{common,run,setup,build}.sh "$package/linux/"
touch "$package/vodka.exe" "$game" "$scratch/Proton/proton"
chmod +x "$scratch/Proton/proton"
printf shader > "$package/shader-replace/0123456789abcdef.pixel.dxil"
run=$package/linux/run.sh
setup=$package/linux/setup.sh

# Isolate system-wide Proton discovery as well as HOME in the test copy.
sed -i "s|/usr/share/steam|\$HOME/system/steam|g" "$package/linux/common.sh"
grep -Fq '/system/steam' "$package/linux/common.sh"
# Replace the pins in the test copy. Exercise both real checksum gates.
cab_hash=$(printf cabinet | sha256sum)
dll_hash=$(printf compiler | sha256sum)
sed -i -E "s/^    compiler_sha=.*/    compiler_sha=${dll_hash%% *}/" "$package/linux/common.sh"
sed -i -E "/^matches_hash .*sdk.cab/s/[0-9a-f]{64}/${cab_hash%% *}/" "$setup"
cat > "$scratch/bin/curl" <<'STUB'
#!/usr/bin/env bash
set -eu
while [[ $1 != -o ]]; do shift; done
printf %s "${CAB:-cabinet}" > "$2"
echo downloaded >> "$RECORD.curl"
STUB
cat > "$scratch/bin/cabextract" <<'STUB'
#!/usr/bin/env bash
set -eu
[[ $3 == -F && $5 == -d ]]
printf %s "${DLL:-compiler}" > "$6/$4"
echo extracted >> "$RECORD.extract"
STUB
cat > "$scratch/bin/umu-run" <<'STUB'
#!/usr/bin/env bash
set -eu
printf '%s\0' "$@" > "$RECORD"
printf '%s\n' "$PWD" "$WINEDLLOVERRIDES" "$LARP_DATA_DIR" "$LARP_CACHE_DIR" \
    "$LARP_SHADER_REPLACE" "${PRESSURE_VESSEL_FILESYSTEMS_RW:-}" "${PROTONPATH:-}" "$WINEPREFIX" > "$RECORD.env"
printf '%s\n' "${LARP_FSR_PATH:-}" "${LARP_DLSS_PATH:-}" "${LARP_MNK_BINDINGS:-}" > "$RECORD.paths"
printf '%s\n' "${LARP_LOG_FILE:-}" > "$RECORD.log-path"
exit "${STATUS:-0}"
STUB
cp "$scratch/bin/umu-run" "$scratch/bin/wine"
chmod +x "$scratch/bin/"*
export HOME="$scratch/home" PATH="$scratch/bin:/usr/bin:/bin" RECORD="$scratch/args"
export PROTONPATH="$scratch/Proton" VODKA_RUNNER=proton WINEPREFIX="$scratch/prefix"
export LARP_LINUX_DATA="$scratch/saves" LARP_LINUX_CACHE="$scratch/cache"
export WINEDLLOVERRIDES='test=n' PRESSURE_VESSEL_FILESYSTEMS_RW='/existing'
unset CARGO_TARGET_DIR WINE LARP_GAME_EXE LARP_LOG_FILE
cd -- "$scratch"

reject() {
    local expected=$1
    shift
    if "$@" > "$scratch/error" 2>&1; then
        printf 'Unexpected success: %s\n' "$*" >&2
        exit 1
    fi
    grep -Fq -- "$expected" "$scratch/error" || { cat "$scratch/error" >&2; exit 1; }
}

reject 'selected runtime changed' env VODKA_EXPECTED_CORE="$scratch/other.exe" bash "$setup" --install-compiler
reject 'Missing Microsoft shader compiler' env VODKA_EXPECTED_CORE="$package/vodka.exe" bash "$setup" --check
[[ ! -e $RECORD.curl ]]
compiler=$package/d3dcompiler_47.dll
printf private > "$package/D3DCompiler_47.dll"
reject 'Refusing to replace' bash "$setup" --install-compiler
[[ $(cat "$package/D3DCompiler_47.dll") == private && ! -e $compiler ]]
mv "$package/D3DCompiler_47.dll" "$scratch/original"
ln -s "$scratch/absent" "$compiler"
reject 'Refusing to replace' bash "$setup" --install-compiler
[[ -L $compiler && ! -e $scratch/absent ]]
unlink "$compiler"
reject 'cabinet checksum mismatch' env CAB=bad bash "$setup" --install-compiler
[[ ! -e $compiler && ! -e $RECORD.extract ]]
reject 'Compiler checksum mismatch' env DLL=bad bash "$setup" --install-compiler
[[ ! -e $compiler ]]
bash "$setup" --install-compiler
bash "$setup" --install-compiler
[[ $(cat "$compiler") == compiler && $(wc -l < "$RECORD.curl") == 3 ]]
if compgen -G "$package/.vodka-compiler.*" >/dev/null; then exit 1; fi

bash "$setup" --check
steam=$HOME/.local/share/Steam
flatpak=$HOME/.var/app/com.valvesoftware.Steam/.local/share/Steam
system=$HOME/system/steam/compatibilitytools.d
install_fake_proton() {
    mkdir -p "$1"
    cp "$PROTONPATH/proton" "$1/proton"
}
expect_proton() {
    env -u PROTONPATH bash "$run" --print-env --config > "$scratch/discovered" 2> "$scratch/advisory"
    grep -Fxq "PROTONPATH=$1" "$scratch/discovered"
    if [[ ${2:-} == warn ]]; then
        grep -Fq 'GE-Proton 11-16' "$scratch/advisory"
    else
        [[ ! -s $scratch/advisory ]]
    fi
}
reject 'Install GE-Proton' env -u PROTONPATH bash "$run" --print-env --config
install_fake_proton "$steam/compatibilitytools.d/GE-Proton-custom"
expect_proton "$steam/compatibilitytools.d/GE-Proton-custom" warn
install_fake_proton "$steam/compatibilitytools.d/GE-Proton11-9"
install_fake_proton "$system/GE-Proton11-15"
expect_proton "$system/GE-Proton11-15" warn
install_fake_proton "$flatpak/steamapps/common/Proton - Experimental"
expect_proton "$flatpak/steamapps/common/Proton - Experimental"
install_fake_proton "$system/GE-Proton11-16"
expect_proton "$system/GE-Proton11-16"
install_fake_proton "$HOME/.steam/root/compatibilitytools.d/GE-Proton11-17"
install_fake_proton "$steam/compatibilitytools.d/GE-Proton12-1"
chmod -x "$steam/compatibilitytools.d/GE-Proton12-1/proton"
expect_proton "$HOME/.steam/root/compatibilitytools.d/GE-Proton11-17"
chmod +x "$steam/compatibilitytools.d/GE-Proton12-1/proton"
expect_proton "$steam/compatibilitytools.d/GE-Proton12-1"
install_fake_proton "$flatpak/compatibilitytools.d/GE-Proton12-2"
expect_proton "$flatpak/compatibilitytools.d/GE-Proton12-2"
PROTONPATH="$system/GE-Proton11-15" bash "$run" --print-env --config > "$scratch/discovered"
grep -Fxq "PROTONPATH=$system/GE-Proton11-15" "$scratch/discovered"
bash "$run" --print-env "$game" > "$scratch/env"
grep -Fq 'LARP_SHADER_REPLACE=Z:' "$scratch/env"
bash "$run" --print-env --prepare full 'Title %1' > "$scratch/preview"
grep -Fq 'prepare-shaders ' "$scratch/preview"
grep -Fq -- '--prepare-mode full' "$scratch/preview"
reject 'requires full, balanced or fast' bash "$run" --prepare
reject 'requires full, balanced or fast' bash "$run" --prepare invalid "$game"
reject 'Choose only one' bash "$run" --config --prepare fast
reject 'Choose only one' bash "$run" --prepare full --dry-run "$game"
reject 'Choose only one' bash "$run" --prepare full --prepare fast "$game"
reject 'no additional arguments' bash "$run" --prepare balanced "$game" -- --execute
reject 'Pass one game path' bash "$run" --prepare fast "$game" "$game"
reject 'Pass the game' bash "$run" --prepare full
reject 'missing or unreadable' bash "$run" --prepare full "$scratch/absent"
touch "$scratch/readme.txt"
reject 'Choose the game executable' bash "$run" --print-env "$scratch/readme.txt"
reject 'Do not forward --execute' bash "$run" --dry-run "$game" -- --console series-s --execute
reject 'Do not forward --execute' bash "$run" --dry-run "$game" -- --execute=true
reject 'missing or unreadable' bash "$run" "$scratch/absent"
reject 'PROTONPATH' env PROTONPATH="$scratch/absent" bash "$run" --config
reject 'separate directories' env LARP_LINUX_CACHE="$LARP_LINUX_DATA/cache" bash "$setup"
reject 'absolute Linux path' env WINEPREFIX=relative bash "$setup"
truncate -s 0 "$package"/shader-replace/*.dxil
reject 'compiled shaders' bash "$setup"
printf shader > "$package/shader-replace/0123456789abcdef.pixel.dxil"
[[ ! -e $RECORD && ! -e $LARP_LINUX_DATA && ! -e $WINEPREFIX && ! -e $LARP_LINUX_CACHE ]]

bash "$run" --dry-run 'Title %1' -- --console series-s -- --execute 'literal $HOME'
mapfile -d '' -t args < "$RECORD"
[[ ${#args[@]} == 8 && ${args[0]} == "Z:${package//\//\\}\\vodka.exe" && ${args[1]} == run ]]
[[ ${args[2]} == "Z:${game//\//\\}" && ${args[3]} == --console && ${args[4]} == series-s ]]
[[ ${args[5]} == -- && ${args[6]} == --execute && ${args[7]} == "literal \$HOME" ]]
grep -Fxq "$LARP_LINUX_DATA" "$RECORD.env"
grep -Fxq 'test=n;d3dcompiler_47=n' "$RECORD.env"
grep -Fq '/existing' "$RECORD.env"
rc=0
STATUS=17 LARP_GAME_EXE="$game" bash "$run" || rc=$?
[[ $rc == 17 ]]
mapfile -d '' -t args < "$RECORD"
[[ ${#args[@]} == 4 && ${args[3]} == --execute ]]

# Every mode scans the executable's own directory and shares Play's cache,
# prefix, working directory, shader pack, mounts and DLL overrides.
cp "$RECORD.env" "$scratch/play.env"
check_prepare() {
    local bin_dir=$1 title_dir=$2 mode=$3
    local -a recorded
    mapfile -d '' -t recorded < "$RECORD"
    [[ ${#recorded[@]} == 5 && ${recorded[0]} == "Z:${bin_dir//\//\\}\\vodka.exe" ]]
    [[ ${recorded[1]} == prepare-shaders && ${recorded[2]} == "Z:${title_dir//\//\\}" ]]
    [[ ${recorded[3]} == --prepare-mode && ${recorded[4]} == "$mode" ]]
}
game_dir=$(dirname -- "$game")
for mode in full balanced fast; do
    bash "$run" --prepare "$mode" 'Title %1'
    check_prepare "$package" "$game_dir" "$mode"
    cmp "$scratch/play.env" "$RECORD.env"
done
rc=0
STATUS=23 LARP_GAME_EXE="$game" bash "$run" --prepare balanced || rc=$?
[[ $rc == 23 ]]
check_prepare "$package" "$game_dir" balanced
literal="$scratch/Game \$(touch injected) & [1]"
mkdir -p "$literal"
touch "$literal/game_scarlett_master.exe"
bash "$run" --prepare full "$literal"
check_prepare "$package" "$literal" full
[[ ! -e $scratch/injected && ! -e $LARP_LINUX_DATA/injected ]]

# Proton can lose stderr. Keep the host path visible and pass a Windows path to the CLI.
bash "$run" --config 2> "$scratch/notice"
grep -Fq "$LARP_LINUX_CACHE/last-run.log" "$scratch/notice"
grep -Fxq "Z:${LARP_LINUX_CACHE//\//\\}\\last-run.log" "$RECORD.log-path"
bash "$run" --print-env --config > "$scratch/preview"
grep -Fxq "LARP_LOG_FILE=$(< "$RECORD.log-path")" "$scratch/preview"
ln -s "$scratch/other" "$LARP_LINUX_CACHE/last-run.log"
bash "$run" --config 2> "$scratch/notice"
grep -Fxq '' "$RECORD.log-path"
grep -Fq 'Skipping non-regular VODKA log' "$scratch/notice"
unlink "$LARP_LINUX_CACHE/last-run.log"
printf keep > "$LARP_LINUX_CACHE/last-run.log"
LARP_LOG_FILE='' bash "$run" --config 2> "$scratch/notice"
grep -Fxq '' "$RECORD.log-path"
grep -Fxq keep "$LARP_LINUX_CACHE/last-run.log"
[[ $(< "$scratch/notice") != *last-run.log* ]]
LARP_LOG_FILE='/run/media/deck/My Logs/session.log' bash "$run" --config
grep -Fxq 'Z:\run\media\deck\My Logs\session.log' "$RECORD.log-path"
grep -Fq '/run/media/deck/My Logs' "$RECORD.env"
LARP_LOG_FILE='C:\logs\session.log' bash "$run" --config
grep -Fxq 'C:\logs\session.log' "$RECORD.log-path"

# A direct launch can use either runtime location. Prepare must see the same one.
fsr_loader=amd_fidelityfx_loader_dx12.dll
mkdir -p "$game_dir/bin/fsr" "$package/fsr"
touch "$game_dir/bin/fsr/$fsr_loader"
env -u LARP_FSR_PATH bash "$run" "$game"
grep -Fxq "Z:${game_dir//\//\\}\\bin\\fsr" "$RECORD.paths"
touch "$package/fsr/$fsr_loader"
env -u LARP_FSR_PATH bash "$run" "$game"
grep -Fxq "Z:${package//\//\\}\\fsr" "$RECORD.paths"
env -u LARP_FSR_PATH bash "$run" --prepare balanced "$game"
grep -Fxq "Z:${package//\//\\}\\fsr" "$RECORD.paths"
LARP_FSR_PATH='' bash "$run" "$game"
[[ -z $(head -n 1 "$RECORD.paths") ]]

# Absolute Linux overrides pass through the same Z: mapping as the game.
# The paths need not exist for --print-env. No access to /run/media is needed.
LARP_FSR_PATH='/run/media/deck/External Drive/fsr' LARP_DLSS_PATH='C:\native\dlss' \
    LARP_MNK_BINDINGS="$scratch/my keys.ini" bash "$run" --config
grep -Fxq 'Z:\run\media\deck\External Drive\fsr' "$RECORD.paths"
grep -Fxq 'C:\native\dlss' "$RECORD.paths"
grep -Fxq "Z:${scratch//\//\\}\\my keys.ini" "$RECORD.paths"
grep -Fq '/run/media/deck/External Drive/fsr' "$RECORD.env"

# Native launcher compatibility modes use the same normalization as --prepare.
reject 'absolute Linux path' bash "$run" --translate 'Title %1'
reject 'Invalid game path' bash "$run" "$game"$'\n'
reject 'newlines' env LARP_LINUX_DATA="$scratch/data"$'\r' bash "$setup"
reject 'absolute Linux' env LARP_FSR_PATH=relative bash "$run" --print-env "$game"
mapfile -d '' -t paths < <(bash "$setup" --print-layout)
[[ ${paths[0]} == "$package/vodka.exe" && ${paths[1]} == "$package/shader-replace" ]]
env -u LARP_LINUX_DATA -u LARP_LINUX_CACHE -u WINEPREFIX XDG_DATA_HOME=bad XDG_CACHE_HOME=bad \
    bash "$setup" --check > "$scratch/xdg"
grep -Fxq "Saves: $HOME/.local/share/vodka/data" "$scratch/xdg"
grep -Fxq "Cache: $HOME/.cache/vodka" "$scratch/xdg"
[[ ! -e $HOME/.cache/vodka && ! -e $HOME/.local/share/vodka ]]
for mode in prepare-shaders translate; do
    LARP_GAME_DIR=/wrong bash "$run" "--$mode" "$scratch/Title %1" -- --pipelines
    mapfile -d '' -t args < "$RECORD"
    [[ ${#args[@]} == 4 && ${args[1]} == "$mode" && ${args[2]} == "Z:${game_dir//\//\\}" && ${args[3]} == --pipelines ]]
done
pack="$scratch/external ' 日本 \$shader"
mkdir "$pack"
printf shader > "$pack/test.dxil"
LARP_SHADER_REPLACE="$pack" LARP_MFG_UNLOCKER=/run/media/test/mfg/file.dll \
    LARP_DLSS_INT8_DIR=/run/media/test/int8 bash "$run" --prepare-shaders "$game" -- --prepare-mode balanced
grep -Fxq "Z:${pack//\//\\}" "$RECORD.env"
grep -Eq '/run/media/test/mfg(:|$)' "$RECORD.env"
grep -Fq '/run/media/test/int8' "$RECORD.env"

# Also exercise a Linux source checkout with a custom Cargo target directory.
touch "$package/.larp-root"
ln -s "$package" "$scratch/checkout"
reject 'outside the checkout' env LARP_LINUX_DATA="$scratch/checkout/saves" bash "$setup"
export CARGO_TARGET_DIR="$scratch/custom target"
bin=$CARGO_TARGET_DIR/x86_64-pc-windows-msvc/release
mkdir -p "$bin" "$package/target"
mv "$package/vodka.exe" "$compiler" "$bin/"
mv "$package/shader-replace" "$package/target/"
bash "$run" --config
mapfile -d '' -t args < "$RECORD"
[[ ${#args[@]} == 2 && ${args[0]} == "Z:${bin//\//\\}\\vodka.exe" && ${args[1]} == config ]]

export VODKA_RUNNER=wine
reject 'initialized 64-bit' bash "$setup"
mkdir -p "$WINEPREFIX"/{drive_c,dosdevices}
ln -s / "$WINEPREFIX/dosdevices/z:"
printf '%064dWine builtin DLL' 0 > "$bin/d3d12.dll"
reject 'Missing native d3d12.dll' bash "$setup"
# Synthetic PE headers only. No executable or vendor DLL is needed.
fake_pe() {
    printf 'MZ%058d\x80\0\0\0%-64sPE\0\0%b%018d\x0b\x02' 0 "$1" "$2" 0
}
fake_pe '' '\x4c\x01' > "$bin/d3d12.dll"
reject 'Missing native d3d12.dll' bash "$setup"
fake_pe 'Wine builtin DLL' '\x64\x86' > "$bin/d3d12.dll"
reject 'Missing native d3d12.dll' bash "$setup"
for dll in d3d12 d3d12core dxgi; do fake_pe '' '\x64\x86' > "$bin/$dll.dll"; done
bash "$run" --config
grep -Fxq '' "$RECORD.log-path"
grep -Fxq 'test=n;d3d12,d3d12core,dxgi=n;d3dcompiler_47=n' "$RECORD.env"
LARP_LOG_FILE="$scratch/wine log.txt" bash "$run" --config
grep -Fxq "Z:${scratch//\//\\}\\wine log.txt" "$RECORD.log-path"
bash "$run" "$game"
cp "$RECORD.env" "$scratch/wine-play.env"
bash "$run" --prepare fast "$game"
check_prepare "$bin" "$game_dir" fast
cmp "$scratch/wine-play.env" "$RECORD.env"

# The source helper must check prerequisites without installing a toolchain
# or invoking Cargo. A real build must pass an absolute compiler path.
printf '[toolchain]\nchannel = "1.98.1"\n' > "$package/rust-toolchain.toml"
for tool in cargo-xwin clang-cl llvm-lib lld-link dxc; do
    ln -s /bin/true "$scratch/bin/$tool"
done
cat > "$scratch/bin/rustup" <<'STUB'
#!/usr/bin/env bash
set -eu
[[ $* == 'target list --installed --toolchain 1.98.1' && $RUSTUP_AUTO_INSTALL == 0 ]] || exit 1
echo x86_64-pc-windows-msvc
STUB
cat > "$scratch/bin/cargo" <<'STUB'
#!/usr/bin/env bash
set -eu
[[ $DXC == /* && $RUSTUP_TOOLCHAIN == 1.98.1 ]] || exit 1
printf '%s\n' "$*" > "$RECORD.cargo"
STUB
chmod +x "$scratch/bin/"{rustup,cargo}
unset RUSTUP_TOOLCHAIN DXC
build=$package/linux/build.sh
reject 'Cannot run DXC' env DXC=/bin/false bash "$build" --check-deps
bash "$build" --check-deps
[[ ! -e $RECORD.cargo ]]
bash "$build"
grep -Fxq 'xwin build --locked --release --target x86_64-pc-windows-msvc -p larp' "$RECORD.cargo"
echo 'Linux launcher checks passed.'
