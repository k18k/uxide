# Elements

This page lists every element with all its properties. How they work together is in [Elements and layout](../guide/elements.md).

"Reactive" means that the property also accepts a closure, `name: move || value`, and then follows the signals it reads. A signal alone and a closure in a variable work too. Since 0.1.2.

## Every visible element

All elements except `Tabs`, `Tab` and `Stack` take these:

| Property | Value | Reactive |
|---|---|---|
| `grow` | Share of the space left in the parent; 0 keeps the natural size | |
| `width`, `height` | Points | yes |
| `min_width`, `max_width` | Points; between them the content decides | yes |
| `element_ref` | A name for [native modules](../guide/modules.md#act-on-an-element) | |
| `opacity` | 0 to 1 | yes |
| `offset_x`, `offset_y` | Points; the neighbours stay where they are | yes |
| `scale`, `rotate` | 1 is the natural size; degrees | yes |
| `flip` | Degrees around the line from top to bottom, like a card | yes |
| `menu`, `context_menu` | `[MenuItem::new("Rename", \|\| …), …]`: a [menu](../guide/controls.md#menus) on a tap, or on a long press | yes |
| `spin`, `pulse` | Milliseconds of one turn, or of fading and coming back, again and again; 0 stops | yes |
| `animate` | Milliseconds a change of the look takes; see [motion](../guide/motion.md) | |
| `appear`, `disappear` | `Appear::Fade`, `Rise`, `Grow` | |
| `label` | What [a screen reader](../guide/accessibility.md) says for the element | yes |
| `selected` | `bool`; tells a screen reader that this is the chosen one | yes |

- Since 0.1.1: `label`, `selected`.
- Since 0.1.2: `min_width`, `max_width`, `element_ref`, `disappear`.
- Since 0.2: `flip`, `menu`, `context_menu`, `spin`, `pulse`, and a `width` or `height` that is reactive.

## View, Row, ScrollView, Layers

A column, a row, a column that scrolls, and children [on top of each other](../guide/motion.md#layers). `gap`, `align` and `justify` mean nothing for `Layers`.

| Property | Value | Reactive |
|---|---|---|
| `padding`, `gap` | Points | |
| `padding_x`, `padding_y` | Points at the start and end, and above and below; win over `padding` | |
| `padding_top`, `padding_bottom`, `padding_start`, `padding_end` | Points on one side; win over the others | |
| `animate_layout` | Milliseconds in which children [glide to a new place](../guide/motion.md#making-room) | |
| `wrap` | `true`: children of a `Row` that do not fit go on in another line. They keep their size, so `grow` means nothing there | |
| `align` | `Align::Start`, `Center`, `End`, `Stretch` (default): across the direction | |
| `justify` | `Justify::Start`, `Center`, `End`, `SpaceBetween`: along the direction | |
| `background` | `Color` or [`Gradient`](../guide/theme.md#gradients) | yes |
| `corner_radius` | Points | |
| `corner_radius_top`, `corner_radius_bottom` | Points; win over `corner_radius`. If both are set and differ, iOS uses the larger one | |
| `shadow` | How high the container floats, in points; it needs a `background`. On iOS its children are not cut off at round corners then | |
| `border_top`, `border_bottom`, `border_start`, `border_end` | Width of a line on one side; win over `border` | |
| `border` | Width of the line, in points | |
| `border_color` | `Color`; the separator color by default | yes |
| `on_click` | Handler; makes the whole container tappable | |
| `disabled` | `bool`; `on_click` and the gestures do nothing, and the container is dimmed | yes |
| `on_long_press`, `on_drag`, `on_pinch` | Handlers for [gestures](../guide/gestures.md) | |
| `scroll`, `stick_to_end` | For a `ScrollView`: [scrolling from code](../guide/scrolling.md) | |
| `on_refresh`, `refreshing` | For a `ScrollView`: [pulling down](../guide/gestures.md) loads again | `refreshing` |

- Since 0.1.1: the `padding` of single sides.
- Since 0.1.2: `animate_layout`, `wrap`, gradients, `corner_radius_top` and `corner_radius_bottom`, `shadow`, the `border` of single sides, `disabled`, the gestures, `scroll`, `stick_to_end`, `on_refresh`.

There are no margins and no absolute positions. A `ScrollView` scrolls up and down only.

## Text

| Property | Value | Reactive |
|---|---|---|
| a string, or `text` | The content | yes |
| `font_size`, `line_height` | Points | |
| `bold` | `bool` | |
| `weight` | `Weight::Regular`, `Medium`, `Semibold`, `Bold` | |
| `font` | A font family; the theme's font by default | |
| `color` | `Color` | yes |
| `align` | `Align` | |
| `max_lines` | The most lines to show; 0 means no limit | |
| `max_scale` | How many times larger the text may get with the size people set in the system | |
| `selectable` | `true`: people can [select and copy](../guide/elements.md#text-to-copy) the text | |
| `spans` | The text in parts [with looks of their own](../guide/elements.md#several-looks-in-one-text) | yes |

Since 0.1.2: `max_scale`, `selectable`. Since 0.5: `spans`.

## Button

| Property | Value | Reactive |
|---|---|---|
| a string, or `text` | The label | yes |
| `on_click` | Handler | |
| `disabled` | `bool` | yes |

## TextInput

| Property | Value |
|---|---|
| `value` | `Signal<String>`, both ways |
| `placeholder` | Shown while the field is empty |
| `secure` | Hides what is typed |
| `keyboard` | `Keyboard::Text`, `Number`, `Decimal`, `Email`, `Phone`, `Url`. With `Decimal` the user may type a dot or a comma, so accept both: `text.replace(',', ".")`. |
| `content` | `ContentType::Name`, `Email`, `Password`, `NewPassword`, `OneTimeCode`; for autofill |
| `multiline` | Several lines that grow with the text: at least three, and with `bare` at least one |
| `max_lines` | With `multiline`: how many lines are shown before the text scrolls, as in a chat. Not on Linux and Windows. Since 0.10 |
| `autofocus` | Takes the keyboard when it appears |
| `focus`, `on_focus`, `on_blur` | [Moving the focus](../guide/scrolling.md#focus) |
| `return_key` | `ReturnKey::Done`, `Go`, `Next`, `Search`, `Send` |
| `plain` | No automatic capitals and corrections |
| `font_size`, `weight` | Points, and `Weight::Semibold` and others |
| `bare` | No line, frame, background or space around the text, for a [look of your own](../guide/elements.md#a-field-with-your-own-look) |
| `on_submit` | Handler for the return key. Above a keyboard of an iPhone with only digits it is a button, since 0.11 |

- Since 0.1.1: `font_size`.
- Since 0.1.2: `focus`, `on_focus`, `on_blur`, `return_key`.
- Since 0.2: `bare`, `weight`.

## Switch

| Property | Value |
|---|---|
| `value` | `Signal<bool>`, both ways |
| `checked` | In place of `value`: what is [saved elsewhere](../guide/controls.md#saved-elsewhere). Reactive |
| `on_change` | `\|wanted: bool\| …`, when the user changes it |

Since 0.6: `checked`, `on_change`.

## IconButton

A button that is only an icon, for a toolbar or a row. Since 0.5.

| Property | Value | Reactive |
|---|---|---|
| `icon` | `icons::PLUS`, or path data of an SVG for a grid of 24×24 | |
| `label` | What it does: a screen reader says it, and on macOS and Linux the pointer shows it. The compiler warns without one. | yes |
| `on_click` | Handler | |
| `disabled` | `bool` | yes |
| `size`, `color` | Those of the icon; 18 points and the color of less important text unless set | `color` |

## Split

Two areas with a line between them that the user drags, for [wide windows](../guide/wide.md#areas-that-the-user-makes-larger). Since 0.5.

| Property | Value |
|---|---|
| two children | The areas. The first one has the size, the second gets the rest |
| `size` | `Signal<f64>`, both ways: the width of the first area in points |
| `min`, `max` | How small and how large the first one can get |
| `vertical` | `true`: the first area stands above the second, and `size` is its height |

## Form

The fields of a [form that comes from a struct](../guide/forms.md), and its button. Since 0.11.

| Property | Value | Reactive |
|---|---|---|
| `form` | What `form::<SignUp>()` returns | |
| `on_submit` | `\|data: SignUp\| …` when nothing is wrong, or [a procedure of the server](../guide/forms.md#with-a-server) | |
| `on_done` | `\|answer\| …`, with the answer of that procedure | |
| a string, or `text` | The button. Without one, call `form.submit()` | yes |
| `disabled` | `bool`: the button waits. With a procedure it does so by itself while the data is on its way | yes |
| `gap` | Points between the fields; 16 unless set | |
| children | A layout of your own. Without any it shows every field | |

## Field

One field of a [form](../guide/forms.md#a-layout-of-your-own). Since 0.11.

| Property | Value | Reactive |
|---|---|---|
| `of` | Which one: `SignUp::EMAIL`, `Order::ADDRESS.then(Address::CITY)`, or `line.then(Line::COUNT)` with an item of [a list](../guide/forms.md#lists) | |
| `label` | In place of that of the struct | yes |
| `placeholder` | An example, shown while it is empty | |
| `form` | Only for two forms of the same struct on one screen | |
| a child | [An element of yours](../guide/forms.md#an-element-of-yours) in place of the usual one | |

## Slider, Select, Segments, RadioGroup, Checkbox, ProgressBar

[Choices and menus](../guide/controls.md) shows them. Since 0.2.

| Element | Properties |
|---|---|
| `Slider` | `value` (`Signal<f64>`), `min`, `max`, `step`, `on_release: \|value: f64\| …`, `disabled` |
| `Select` | `value` (a signal of any type), `options: [(value, "Text"), …]`, `placeholder`, `disabled` |
| `Segments`, `RadioGroup` | `value`, `options`, `disabled` |
| `Checkbox` | `value` (`Signal<bool>`), or `checked` and `on_change` like a [`Switch`](#switch); a string or `text`, `disabled` |
| `ProgressBar` | `value` from 0 to 1; without it the end is unknown |

`min`, `max`, `options`, `disabled`, `text` and the `value` of a `ProgressBar` can follow signals.

## Image

| Property | Value |
|---|---|
| `source` | The address of the picture; can follow a signal |
| `placeholder` | `Color` until the picture is there; the surface color by default |
| `corner_radius` | Points |
| `alt` | `String`: what the picture shows, for screen readers |
| `on_load`, `on_error` | Handlers: the picture is there, or could not be loaded |

Give it a `width` and a `height`. When a picture needs a header, such as `Authorization`, build it with methods: `Image::new().source(url).header("Authorization", token)`.

Since 0.1.2: `placeholder`, and a `source` that follows a signal.

## Icon

| Property | Value | Reactive |
|---|---|---|
| `path` | One of `icons::…`, or SVG path data for a 24×24 grid | |
| `size` | Points; 24 by default | |
| `stroke` | Thickness of the line on the grid; 2 by default | |
| `color` | `Color`; the text color by default | yes |

Built in: `HOME`, `USER`, `USERS`, `SETTINGS`, `SEARCH`, `PLUS`, `MINUS`, `CHECK`, `CLOSE`, `CHEVRON_LEFT`, `CHEVRON_RIGHT`, `CHEVRON_UP`, `CHEVRON_DOWN`, `ARROW_LEFT`, `ARROW_RIGHT`, `MENU`, `MORE`, `CALENDAR`, `CLOCK`, `LIST`, `EDIT`, `TRASH`, `BELL`, `MAIL`, `PHONE`, `LOCK`, `CAMERA`, `IMAGE`, `SHARE`, `STAR`, `HEART`, `INFO`, `ALERT`, `REFRESH`, `EYE`, `LOG_OUT`, `BUILDING`, `FILE`.

## Canvas

[Charts and drawings](../guide/canvas.md), 200 points high unless `height` or `grow` is set. Since 0.1.2.

| Property | Value |
|---|---|
| `shapes` | `\|size: Size\| vec![…]`: what to draw; runs again when the size or a signal in it changes |
| `on_hold` | `\|place: Option<Point>\| …`: a finger rests on the canvas, moves over it, or leaves |

## Video

[Films](../guide/media.md#show-a-film). Give it a `height` or `grow`. Since 0.2.

| Property | Value |
|---|---|
| `source` | The address of a film |
| `player` | A [player](../guide/media.md#a-player) of your own, instead of a `source` |
| `controls`, `autoplay`, `muted`, `repeat`, `cover` | `bool` |

## Lottie

[Animations from a designer](../guide/media.md#lottie-animations). Since 0.3.

| Property | Value | Reactive |
|---|---|---|
| `source` | The address of a Lottie file, in JSON or as `.lottie` | yes |
| `playing`, `speed` | `true` and 1 without them | yes |
| `progress` | 0 to 1; goes there whenever it changes | yes |
| `repeat`, `cover` | `bool` | |
| `still`, `ignore_reduced_motion` | What people see who want [less motion](../guide/media.md#less-motion); play anyway | |
| `on_end`, `on_error` | Handlers; the second gets the reason | |

Give it a `height`.

## WebView

[A web page](../guide/web-view.md#a-page-in-the-app) in the app. Give it a `height` or `grow`. Since 0.1.2.

| Property | Value | Reactive |
|---|---|---|
| `source`, `html` | The address of a page, or the page itself | yes |
| `page` | A handle from `web_page()` | |
| `media` | `bool`: the page may use the camera and the microphone | |
| `on_load`, `on_error`, `on_message`, `on_navigate` | Handlers | |

## Native

[An element of your own](../guide/native.md), made with `Native::new(…)`.

## Spinner

Shows that something is going on. It has no properties of its own.

## List

| Property | Value | Reactive |
|---|---|---|
| `count` | Number of rows | yes |
| `row` | `move \|index: Signal<usize>\| ux! { … }`; runs once per reused row | |
| `on_select` | `move \|index: usize\| …` | |
| `columns`, `gap` | How many items stand [side by side](../guide/conditions.md#side-by-side), and the space between them | `columns` |
| `separators` | `false` for no lines between rows; `Separators::Inset(68)` starts them after a picture | |
| `row_padding` | Points around the content of a row; 12 above and below and 16 at the sides by default. With `0` the background of a row reaches both edges | |
| `on_swipe` | `("Delete", \|index\| …)`: [a row is swiped away](../guide/gestures.md) | |
| `on_move` | `\|from, to\| …`: [a row is taken to another place](../guide/gestures.md#putting-a-list-in-another-order) | |
| `scroll`, `stick_to_end` | [Scrolling from code](../guide/scrolling.md) | |
| `on_refresh`, `refreshing` | [Pulling down](../guide/gestures.md) loads again | `refreshing` |

- Since 0.1.2: `separators`, `row_padding`, `on_swipe`, `on_move`, `scroll`, `stick_to_end`, `on_refresh`.
- Since 0.2: `columns`, `gap`. `on_swipe` and `on_move` do not work with `columns`.

See [Long lists](../guide/conditions.md#long-lists).

## Tabs and Tab

`Tabs` holds `Tab`s. It is a bar at the bottom of a phone and a [sidebar where there is room](../guide/wide.md).

| Property of `Tabs` | Value |
|---|---|
| `selected` | `Signal<usize>`, both ways: the position of the tab on screen |

| Property of `Tab` | Value | Reactive |
|---|---|---|
| `title` | Text under the icon | |
| `icon` | SVG path data, such as `icons::HOME` | |
| `badge` | Short text on the icon; none when empty | yes |

## Stack

| Property | Value |
|---|---|
| `title` | The title of the first screen; can follow signals. A pushed screen uses [`set_title`](../guide/navigation.md#the-title-bar) and `header_action` |
| `action` | `(icons::PLUS, "New order", \|\| …)`: a button in the title bar. May be given several times |
| `hide_header` | Hides the title bar |

Since 0.1.2: `action`, `set_title`, `header_action`, and a `title` that follows signals.
