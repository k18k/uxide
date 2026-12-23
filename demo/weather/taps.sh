# What the demo taps on the Android device after each step.
after_step() {
  case "$1" in
    1-*) tap 'text="Add one"'; tap 'text="Add one"'; tap 'text="Add one"'; sleep 2 ;;
    4-*) tap 'text="Lisbon"'; sleep 4; key 4; sleep 2 ;;
    5-*) tap 'class="android.widget.Switch"'; sleep 5 ;;
  esac
}
