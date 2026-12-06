use rune::Color;

// The paper and ink tones are authored in sRGB and painted in Rune's linear space.
pub(super) const PAPER: Color = Color {
    r: 0.004391,
    g: 0.006512,
    b: 0.016807,
    a: 1.0,
}; // #0e1323
pub(super) const CHROME: Color = Color {
    r: 0.006995,
    g: 0.010330,
    b: 0.023153,
    a: 1.0,
}; // #141a2a
pub(super) const PANEL: Color = Color {
    r: 0.005605,
    g: 0.008568,
    b: 0.020289,
    a: 1.0,
}; // #111727
pub(super) const LINE: Color = Color {
    r: 0.020289,
    g: 0.027321,
    b: 0.054480,
    a: 1.0,
}; // #272e42
pub(super) const INK: Color = Color {
    r: 0.701102,
    g: 0.533276,
    b: 0.428690,
    a: 1.0,
}; // #dac1af
pub(super) const SOFT: Color = Color {
    r: 0.428690,
    g: 0.371238,
    b: 0.417885,
    a: 1.0,
}; // #afa4ad
pub(super) const MUTED: Color = Color {
    r: 0.234551,
    g: 0.258183,
    b: 0.366253,
    a: 1.0,
}; // #858ba3
pub(super) const ACCENT: Color = Color {
    r: 0.417885,
    g: 0.434154,
    b: 0.863157,
    a: 1.0,
}; // #adb0ef
pub(super) const ACCENT_BG: Color = Color {
    r: 0.018500,
    g: 0.026241,
    b: 0.059511,
    a: 1.0,
}; // #252d45
pub(super) const LIGHT: Color = Color {
    r: 0.887923,
    g: 0.701102,
    b: 0.564712,
    a: 1.0,
}; // #f2dac6
pub(super) const FADED: Color = Color {
    r: 0.078187,
    g: 0.082283,
    b: 0.124772,
    a: 1.0,
}; // #4f5163
pub(super) const DIMMED: Color = Color {
    r: 0.144128,
    g: 0.138432,
    b: 0.194618,
    a: 1.0,
}; // #6a687a
pub(super) const ERROR: Color = Color {
    r: 0.887923,
    g: 0.376262,
    b: 0.274677,
    a: 1.0,
}; // #f2a58f
pub(super) const SELECTION: Color = Color {
    r: 0.034340,
    g: 0.042311,
    b: 0.095307,
    a: 1.0,
}; // #343a57
pub(super) const WORD_MARK: Color = Color {
    r: 0.223228,
    g: 0.258183,
    b: 0.552011,
    a: 1.0,
}; // #828bc4
pub(super) const SENTENCE_MARK: Color = Color {
    r: 0.401978,
    g: 0.238398,
    b: 0.401978,
    a: 1.0,
}; // #aa86aa
pub(super) const PARAGRAPH_MARK: Color = Color {
    r: 0.473531,
    g: 0.250158,
    b: 0.187821,
    a: 1.0,
}; // #b78978
pub(super) const GHOST: Color = Color {
    r: 0.122139,
    g: 0.111932,
    b: 0.147027,
    a: 1.0,
}; // #625e6b
