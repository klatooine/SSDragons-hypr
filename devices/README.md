# Adding a device

The first part is about mice. For a headset, see [a headset](#a-headset).

drg changes the DPI and the polling rate of the mice that have a file in [`mice`](mice). Each file is one
mouse, and adding yours takes no programming.

Anything else about the mouse (its battery in the bar, the speed of the pointer, the scroll) works with any
mouse and needs no file.

## Is it possible with mine?

Yes, if it is a Logitech that speaks HID++ 2.0, which is nearly every wireless one of the last ten years, and
it only has the usual buttons: the two main ones, the wheel and up to two at the side. Mice with more buttons
have to wait: when drg chooses the DPI, the profile stored in the mouse goes off, and what those buttons do is
in that profile.

Mice of other brands speak other languages. That does take programming: see [another language](#another-language).

## The steps

1. Plug in the mouse, or its receiver, and run this in a folder of yours:

   ```
   drg device report
   ```

   It asks for your password, because the computer protects the files that mice and keyboards share. It asks
   the mouse what it is and what it can do, changes nothing in it, and leaves two files. For example:

   - `g305-lightspeed.toml`, the file of your mouse;
   - `g305-lightspeed.answers`, each question with its answer. The tests use it, so that nobody breaks your
     mouse without noticing. It has the name of the model, not your serial number.

2. Use the new file on this computer, until it restarts:

   ```
   drg device try g305-lightspeed.toml
   ```

   Then change the DPI and the polling rate in Settings, Devices, Mouse. Switch the mouse off and on: your
   values have to come back.

3. If all that works, write `tested = true` in the file, put both files in `devices/mice` and open a pull
   request. Or open an issue with the two files, and somebody will do it.

`drg device` lists the mice there are, and `drg device forget g305-lightspeed` stops using your file.

## What the file says

```toml
name = "Logitech G305 Lightspeed"
protocol = "hidpp20"       # the language it speaks
wireless = "046d:4074"     # its number through the receiver
cable = "046d:c0xx"        # and with the cable, if it can: one of the two is enough
buttons = "usual"
tested = false             # true when somebody has tried it with the real one
```

- The name of the file is the one that the settings use: small letters, figures and dashes.
- **Never the number of the receiver** (`046d:c5xx`). Keyboards write through it too, and drg refuses it.
- `dpi = "100-12000/50"`, from, to and the step, is only for a mouse that does not say which ones it has.
  Several ranges go with commas.

When drg is installed or updated, it gives the person at the computer permission to talk to the devices of these
files, and to no other device.

## Another language

A file in [`rust/core/src/mouse`](../rust/core/src/mouse), such as `hidpp20.rs`, with the functions of `Protocol`
in [`mouse.rs`](../rust/core/src/mouse.rs):

| Function | |
|---|---|
| `speaks` | whether that part of the mouse is the one that answers |
| `is_receiver` | the numbers that are never opened, because keyboards use them |
| `look` | the DPI, the polling rate and the ones it has |
| `put` | change them, without writing to the memory of the mouse |
| `let_go` | leave it as it is on its own |
| `report`, `replay` | what `drg device report` writes, and a mouse made from it for the tests |

Then add it to `PROTOCOLS`, and its mice can use `protocol` with that name. Do not copy code from
OpenRazer, Solaar or libratbag unless its license is compatible with MIT.

## A headset

Each file of [`headsets`](headsets) is one wireless headset. Today drg speaks the language of the SteelSeries
Arctis Nova 7 family, and a file is for another one that speaks the same.

```toml
name = "Arctis Nova 7"
protocol = "nova"        # the language it speaks
ids = ["1038:2202"]      # its numbers, as lsusb gives them with its receiver plugged in
battery = "levels"       # "levels", from 0 to 4, or "percent"
chatmix = true           # it has the wheel between the game and the chat
sidetone = true          # it can play your own voice
save = true              # only if it forgets the sidetone when it turns off
tested = false           # true when somebody has tried it with the real one
```

`drg device try my-headset.toml` uses it on this computer until it restarts. Then look at `drg headset` with the
headset on, off and charging, turn the wheel, and try each option in Settings, Devices, Headset. If it all works, put
the file in `devices/headsets`, with `tested = true`, and open a pull request. `drg device report` is only for mice.

Another language is a file in [`rust/core/src/headset`](../rust/core/src/headset), such as `nova.rs`, with the
functions of `Protocol` in [`headset.rs`](../rust/core/src/headset.rs). HeadsetControl is GPL: what a headset
understands can be learnt from it, but its code cannot be copied here. Meanwhile, drg uses HeadsetControl, if it is
installed, with the headsets that have no file.

Check it all with `cargo test` in the `rust` folder.
