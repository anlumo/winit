The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/).

The sections should follow the order `Added`, `Changed`, `Deprecated`,
`Removed`, and `Fixed`.

Platform specific changed should be added to the end of the section and grouped
by platform name. Common API additions should have `, implemented` at the end
for platforms where the API was initially implemented. See the following example
on how to add them:

```md
### Added

- Add `Window::turbo()`, implemented on X11, Wayland, and Web.
- On X11, add `Window::some_rare_api`.
- On X11, add `Window::even_more_rare_api`.
- On Wayland, add `Window::common_api`.
- On Windows, add `Window::some_rare_api`.
```

When the change requires non-trivial amount of work for users to comply
with it, the migration guide should be added below the entry, like:

```md
- Deprecate `Window` creation outside of `EventLoop::run`

  This was done to simply migration in the future. Consider the
  following code:

  // Code snippet.

  To migrate it we should do X, Y, and then Z, for example:

  // Code snippet.

```

The migration guide could reference other migration examples in the current
changelog entry.

## Unreleased

### Added

- On Wayland, emit `WindowEvent::Occluded` when the compositor suspends or resumes the window
  (xdg-shell v6 `suspended` state).
- On Wayland, added ext-background-effect-v1 support.
- On Wayland, add `WindowExtWayland::is_blurred`.
- On macOS, add `WindowExtMacOS::set_cursor_passthrough`, for a window whose content view has another
  view below it.

### Changed

- On macOS, keep Ctrl-Tab and Cmd-Tab with the public `performKeyEquivalent:` instead of the private
  `_wantsKeyDownForEvent:`.
- On macOS, use the public cursors of macOS 15 for `CursorIcon::ZoomIn`, `ZoomOut`, `ColResize`,
  `RowResize` and the resizing of corners, and the system's pictures where there is none, instead of
  private methods of `NSCursor`. `CursorIcon::Wait` and `Progress` are now the arrow.
- On macOS, blur the background with `NSVisualEffectView` instead of the private
  `CGSSetWindowBackgroundBlurRadius`, for which the Mac App Store refuses an application that has it,
  called or not. It is the system's material now, with a tint that follows the theme, and no longer
  a plain blur.

### Removed

- On Wayland, removed the blur with KDE's `org_kde_kwin_blur` protocol, which KWin 6.7 no longer has,
  and with it the dependency on `wayland-protocols-plasma`.

### Fixed

- On macOS, fix the hot spot of `CursorIcon::Move`, `AllScroll` and `Cell`, whose y was their x.
- On macOS, no longer panic when the system has no picture for a cursor.
- On X11, report the bottom-right corner of `Window::set_ime_cursor_area` to the input method, so that its window does not cover the text being composed.
- On macOS, fix the scancode conversion of `IntlBackslash`, `IntlRo`, the audio volume keys and others.
- On macOS, fix a crash when a window is dropped on macOS 26.
- On Windows, refresh the title bar on `Window::set_theme`, and let `Window::theme` return the new theme.
- On Windows 11, fix a window that is dragged onto a monitor with another DPI being moved away from the cursor.
- On Wayland, reduce the amount of empty `Ime::Preedit` events, and send none for a window that has the IME disabled.
- On X11, fix a click of the wheel reported by a button, as remote desktops do, being counted twice.
- On Windows, no longer report a size of zero while a window is minimized.
- On Windows, fix a freeze when a program such as Punto Switcher switches the keyboard layout.
- On Linux, fix the scancode conversion of the browser, launcher, editing and media keys.
- On Android, add the scancode conversion of the Japanese, browser, `Help`, `CapsLock` and `Eject` keys.
- On macOS, fix the cursor range of `Ime::Preedit` when the text has characters outside the BMP, such as emojis.
- On Wayland, fix a protocol error with compositors that have a `wl_surface` older than version 3.
- On Windows, fix a leaked `HDC` on every query of a window's DPI.
- On Windows, fix a deadlock when the taskbar is created anew, as after a restart of the Explorer.
- On macOS, fix input methods that call `unmarkText` before `insertText`, or that ask for the attributes of marked text.
- On Wayland, let `Window::drag_window`, `drag_resize_window` and `show_window_menu` work from a touch.
- On Windows, fix a window that is always on top and has no decorations getting no swapchain.
- On Windows, fix an overflow on the largest horizontal scroll.
- On Wayland, fix the input method being lost when a seat loses one of its devices.
- On Wayland, fix a panic when a window is dropped in the event handler that created it.
- On macOS, tell the input method about mouse events, so that a click ends a composition.
- On macOS, end the composition in the input method too when the IME is disabled.
- On Windows, fix the cursor of `Ime::Preedit` after characters outside the BMP, such as emojis.
- On macOS, take the text of the Character Viewer and other system services as `Ime::Commit`.
- On Windows, fix a white rectangle showing up in a transparent window.
- On Windows, take dark mode from the registry, since the undocumented function can give the wrong theme on Windows 11.
- On Wayland, fix the minimum and maximum size and the resize increments: they are kept while the window is not resizable, leave out the title bar no more, and an increment of zero no longer panics.
- On X11, fix a panic when the size or position of a window is asked for that the X server has already destroyed.
- On Windows, fix the event loop losing its wake-ups when another program sends `WM_CLOSE` to all of the application's windows.
- On X11, cancel the composition on Escape instead of committing a control character.
- On Windows, fix a panic on a dead key whose key press was already sent.
- On Wayland, send the serial of the latest input with the request for an activation token, so that the compositor honors the token.
- On Windows, add the scancode conversion of the `Undo`, `Cut`, `Copy`, `Paste`, `Help`, `Eject`, `Sleep`, `WakeUp`, `Lang3` and `Lang4` keys.
- On X11, fix the modifiers that are already down when a window gets the focus not being reported.
- On X11, keep clicks and changes of the focus behind the keys typed before them that an input method still has.
- On macOS and iOS, fix a crash on a text with half of a surrogate pair. On macOS an emoji typed in two halves, as programs that type for the user do, arrives whole.
