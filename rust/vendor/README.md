Libraries as published, each with its changes marked "drg":

- `iced_wgpu` 0.14.0. Without it, on graphics cards that only have OpenGL (the 2015 MacBook
  Pro), panels leave marks over the bar and the text turns gray.
- `iced_wgpu`, besides, so that a window opens at once and costs only its own size:
  - The fonts of the system are read once for each program, and only when a drawing has text
    in it. As published, every new window reads all of them for its first icon.
  - A window that closes leaves its icons, already drawn, to the next one that opens. Photos
    are let go.
  - Smooth edges use a buffer of the size of each window. As published there is a single one,
    as big as the biggest window so far, and the bar pays for a whole screen in every frame.
- `layershellev` and `sessionlockev` 0.16.1, two changes. Without the first, every time a
  keyboard is plugged in, paired or unpaired, each click starts counting once more. Without the
  second, each program wakes up fifty times a second with nothing to do: compare
  `voluntary_ctxt_switches` in `/proc/<pid>/status` a few seconds apart.
- `sessionlockev`, besides: when the compositor turns the lock down, it ends with an error.
  Without it, `drg-lock` would stay open, invisible and without locking anything.

To update iced, copy the new versions and see whether the changes are still needed. The tests
cannot tell: it takes `WGPU_BACKEND=gl drg-shell`, and plugging a keyboard in.
