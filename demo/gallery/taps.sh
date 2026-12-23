# What the demo taps on the Android device after each step.
after_step() {
  case "$1" in
    2-*) tap 'text="Photograph"'; sleep 4; tap 'text="Painting"'; sleep 2 ;;
    3-*) tap 'text="Portrait of Dora Wheeler"'; sleep 4; key 4; sleep 2 ;;
    4-*)
      # The heart is at the right end of the card's title row.
      set -- $(place 'text="Portrait of Dora Wheeler"')
      [ $# -eq 4 ] && tap_at 950 $(( ($2 + $4) / 2 + 20 ))
      sleep 2; tap 'text="Saved"'; sleep 4; tap 'text="Explore"'; sleep 2 ;;
    5-*)
      tap 'text="Search"'; sleep 2; tap 'class="android.widget.EditText"'; sleep 1
      write monet; key 66; sleep 5; tap 'text="Explore"'; sleep 2 ;;
    6-*)
      set -- $(place 'text="Discover"')
      [ $# -eq 4 ] && tap_at 965 $(( ($2 + $4) / 2 - 20 ))
      sleep 2; tap 'class="android.widget.Switch"'; sleep 4; tap 'class="android.widget.Switch"'; sleep 2
      tap 'text="Done"'; sleep 2 ;;
    7-*) sleep 6; tap 'text="Portrait of Dora Wheeler"'; sleep 3; tap 'class="android.widget.RatingBar"' 70; sleep 5 ;;
  esac
}
