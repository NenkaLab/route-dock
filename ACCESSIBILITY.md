# Accessibility

RouteDock is meant to work with a keyboard, a screen reader, large text or a magnifier. Some barriers remain, and they are listed below.

## What works

**Keyboard**

- Tab, the arrow keys, Space, Enter and Esc reach every control. A focus ring shows when you use the keyboard.
- Alt+1 to 8 open the pages, Ctrl+F searches and Ctrl+S saves.
- On the canvas, the arrow keys move the selected blocks and Ctrl with an arrow key goes to the next block. Enter edits a block and Shift+F10 opens its menu. With no block selected, Enter opens the chat while others are on the canvas.
- Global hotkeys and `routedock-ctl` work without the window.

**Screen readers**

- Controls have a role and a name through UI Automation, NSAccessibility and AT-SPI.

**Display**

- Light and dark themes, a theme color, and separate text sizes for the app and the log.
- Success and warning colors have a contrast of at least 4.5:1.

## Known barriers

- NVDA, JAWS, Narrator, VoiceOver and Orca have not been tested systematically.
- Linking two blocks needs a mouse. **New card** on Home makes a linked card with the keyboard.
- A screen reader does not describe how blocks are linked. Home lists the cards with their outbound.
- The web app cannot be read by a screen reader. Use `routedock-ctl` on the PC instead.
- Windows high contrast and reduced motion settings are not followed.

## Reporting a barrier

Use the [accessibility form](https://github.com/NenkaLab/route-dock/issues/new?template=accessibility.yml). Say what you were trying to do, what got in the way and which assistive technology you use.
