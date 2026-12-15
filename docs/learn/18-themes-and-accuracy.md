# 18. One theme for every window, and honest numbers

## The pill follows the theme

The pill is its own small page (`ui/pill.html`), separate from the app window. When you pick
a colour theme, the window sends `{"do":"theme"}`; Rust saves it and calls `pill.theme(name)`.
When mello starts, Rust writes the saved theme into the pill's page before it loads
(`PILL_THEME`), so it never flashes the wrong colours.

A theme changes two things in the pill: the six colours of its glow and drop, and a tint in
the glass (plum for Cotton Candy, teal for Blue Lagoon, blue for Frutiger Aero). The glass
stays dark so the light words are always readable. The test
`the_pill_wears_the_same_colours_as_the_window` reads the colours out of all three files and
fails if they ever drift apart.

## Accuracy you can see

`catalog::PASSED_CHECK` keeps, for each language and voice, the share of words it got wrong
in the real-speech test. `accuracy_line` turns that into "77% of words right in our test"
(characters for Chinese, Cantonese, Japanese and Thai). The welcome and the Voices page show it
under each voice. The bar is 25% wrong; the test `every_passed_pair_is_a_real_model_for_that_language`
refuses an entry over it.
