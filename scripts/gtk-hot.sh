#!/bin/bash
# Hot reload on Linux: new code comes into the program that runs, which keeps its state and its
# open screens. Needs what scripts/desktop.sh needs.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD

fail() { echo "error: $*" >&2; cat "$log" >&2; exit 1; }
cargo build -q -p uxide-cli --locked
folder=$(mktemp -d) log=$folder/log.txt
"$root/target/debug/uxide" new "$folder/app" >"$log"
cd "$folder/app"
cargo add -q uxide --path "$root"
cat >src/lib.rs <<'CODE'
use uxide::prelude::*;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Tea(u32);

#[component]
fn App() -> impl IntoView {
    let (count, tea) = (signal(0), signal(Tea(0)));
    routes(|| Page::Home, |page| if let Page::Note { id } = page { push("Note", move || ux! { Note { id } }) });
    if count.get_untracked() == 0 {
        count.set(1);
        tea.set(Tea(5));
        after(300, || go(Page::Note { id: 7 }));
    }
    effect(move || println!("first code: {} {}", count.get(), tea.get().0));
    ux! { Stack { title: "Home", Text { "{count}" } } }
}

#[derive(Route)]
enum Page {
    #[route("/")]
    Home,
    #[route("/notes/{id}")]
    Note { id: u32 },
}

#[component]
fn Note(id: u32) -> impl IntoView {
    println!("first note {id} in process {}", std::process::id());
    ux! { Text { "{id}" } }
}

#[uxide::main]
fn main() {
    uxide::launch(App);
}
CODE
run=()
[ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ] || run=(xvfb-run --auto-servernum)
[ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ] || run+=(dbus-run-session --)
XDG_DATA_HOME=$folder/data "${run[@]}" "$root/target/debug/uxide" run gtk --hot >"$log" 2>&1 &
command=$!
trap 'kill $command 2>/dev/null || true; pkill -f "$folder" || true' EXIT
wait_for() {
    for _ in $(seq "$2"); do
        ! grep -q "$1" "$log" || return 0
        ! grep -q "Could not load" "$log" || break
        kill -0 $command 2>/dev/null || break
        sleep 1
    done
    fail "nothing says: $1"
}
wait_for "first note 7" 900
sed -i 's/first /second /' src/lib.rs
wait_for "second code: 1 5" 120
wait_for "second note 7" 20
[ "$(grep -o 'note 7 in process .*' "$log" | sort -u | wc -l)" = 1 ] || fail "the program was started again"
echo 'fn broken(' >>src/lib.rs
wait_for "Waiting for the next change" 120
sed -i -e '/^fn broken($/d' -e 's/second /third /' src/lib.rs
wait_for "third code: 1 5" 120
[ "$(grep -o 'note 7 in process .*' "$log" | sort -u | wc -l)" = 1 ] || fail "the program was started again"
# A computer without a service for screen readers is no mistake of the app.
! grep -E 'CRITICAL|Gtk-WARNING|panicked' "$log" | grep -v 'address of the accessibility bus' || fail "see above"
grep -E "Reloaded|hot reload kept" "$log"
echo "Hot reload works on Linux."
