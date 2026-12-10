# Accessibility

SleepGo aims to be usable by everyone who writes Go on a Mac. This page describes
what works today, what doesn't yet, and how to tell us about barriers.

## Supported environment

- macOS 11 or later, on the SleepGo version from the `main` branch or the latest release.
- SleepGo is a native app drawn with [egui](https://github.com/emilk/egui). It exposes
  its interface to macOS accessibility services through
  [AccessKit](https://github.com/AccessKit/accesskit) (`accesskit_macos`).

## What works

- **Keyboard:** the whole IDE follows GoLand's default macOS keymap, with more than
  a hundred shortcuts (Search Everywhere, Switcher ⌃Tab, tool windows, navigation,
  refactoring, run/debug). See [FEATURES.md](FEATURES.md) for the full list.
- **Size:** the UI font size (Settings › Appearance, 11–18 pt) and the editor font
  size (Settings › Editor, 10–24 pt) are adjustable; View › Zoom In/Out IDE and
  Increase/Decrease Font Size work as in GoLand.
- **Contrast and themes:** Islands Dark and Islands Light themes. The terminal raises
  text contrast to at least 4.5:1 (WCAG AA) against its background.
- **Color is not the only signal:** errors and warnings are drawn as wavy underlines
  and listed with their messages in the Problems tool window, and Git changes have
  markers in the gutter.

## Known limitations

- **Screen readers (VoiceOver):** standard controls such as buttons, menus, checkboxes
  and text fields are announced. The code editor, the terminal and some custom views
  (Project tree, diff and merge windows, Markdown preview) are drawn directly and
  are only partly exposed, so their content isn't read reliably yet.
- **Motion:** a few short animations (tab switching, about 150–180 ms) can't be
  turned off yet, and SleepGo doesn't follow macOS "Reduce motion" yet.
- **High-contrast theme:** there is no dedicated high-contrast theme yet.
- The Light theme hasn't been checked on every screen.

## Reporting a barrier

If something in SleepGo is hard or impossible for you to use, please
[open an issue](https://github.com/madamadajpn/sleepgo/issues/new/choose) and mention
**accessibility** in the title. It helps to include:

- what you were trying to do and what got in the way,
- the assistive technology you use (for example VoiceOver, Zoom, Full Keyboard Access),
- your macOS version.

Accessibility reports are treated as bugs, not feature requests.
