# CrackleCheck

**Find out if your USB sound card is crackling because audio is getting lost on the way.**

A bad cable or a fussy USB port can make a sound card drop tiny pieces of audio, without Linux logging a single error. CrackleCheck estimates how many, so you can swap a cable and see a number change instead of guessing by ear. It works on your computer only and sends nothing anywhere.

```
$ cracklecheck old cable
Sound Blaster X4
Port 3-2, controller 0000:0e:00.4
Measuring for 30 seconds at 48000 Hz...

SOME LOSS: about 1.2 lost packets per second
```

## Features

- **Silent**: it plays silence, so you can run it as often as you like
- **Tells loss from clock error**: every sound card runs slightly fast or slow, and that alone can look like loss
- **Keeps a log** with your notes, so you can compare cables and ports: `cracklecheck --log`
- **Says when it can't tell**, for cards the test doesn't work with

## Where it came from

A Creative Sound Blaster X4 had a faint crackle, and nothing in the logs. These are the measurements that tracked it down, made with the script this tool grew out of:

| Port | Cable | Lost packets per second |
| --- | --- | --- |
| USB 2 | original | 7 to 10 |
| USB 3, on another controller | original | about 1.2 |
| the same USB 3 port | another one | 0 |

## What to try if it finds loss

1. Another cable
2. Another port
3. A port on another USB controller (`lsusb -t` shows which bus each device is on)

Test again after ten minutes or so. A fresh connection can look fine at first.

## Good to know

This is an estimate, not a count. It relies on the card asking for extra audio when some goes missing, and not every card does. So a high result is a strong hint, but a clean one doesn't prove that nothing is lost. [How it works](docs/how-it-works.md) explains why.

It is early software, and the method has only been proven on one model so far, the Sound Blaster X4. Reports from other cards are very welcome.

## Download

Get the Linux build from the [releases page](../../releases), unpack it and run `./cracklecheck`. It needs PipeWire with its command line tools (`pw-play` and `pw-dump`).

## Licence

Free and open source under the [GNU GPL v3 or later](LICENSE). Want to build it yourself? See [BUILDING.md](BUILDING.md).
