set -euo pipefail
lab=$(cd "$(dirname "$0")" && pwd)
name=${1:?usage: bash send-pair.sh NAME VARIANT OLD.apk NEW.apk SCENE ...}
variant=${2:?missing variant}
a=${3:?missing old APK}
b=${4:?missing new APK}
shift 4
scenes=$(IFS=,; echo "$*")
python3 -B "$lab/pair.py" "$name" "$variant" "$scenes" >/dev/null
export PATH="${ANDROID_HOME:-$HOME/Library/Android/sdk}/build-tools/36.0.0:$PATH"
check_package() {
    local report
    report=$(aapt2 dump permissions "$1")
    [[ "$report" == "package: $2" ]] || { echo "Expected permission-free $2 in $1" >&2; exit 1; }
    aapt2 dump badging "$1" | grep "^launchable-activity: name='org.telegram.loom.lab.LabActivity'" >/dev/null
}
check_package "$a" org.telegram.loom.lab
check_package "$b" org.telegram.loom.lab.b
dir="${FW_HANDOVER:?}/phone"
mkdir -p "$dir"
for file in "$dir/$name".{apk,b.apk,req,json,txt} "$HOME/farm/night/results/$name".{json,txt}; do
    [[ ! -e "$file" ]] || { echo "Name already in use: $name" >&2; exit 1; }
done
cp "$a" "$dir/$name.apk"
cp "$b" "$dir/$name.b.apk"
printf 'pair-v1 %s %s\n' "$variant" "$scenes" > "$dir/$name.tmp"
mv "$dir/$name.tmp" "$dir/$name.req"
echo "$dir/$name.req"
