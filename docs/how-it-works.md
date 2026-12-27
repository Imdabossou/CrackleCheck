# How it works

USB audio is sent in small packets at fixed moments, and a packet that goes missing is never sent again. Linux isn't told, so nothing appears in the logs.

Most better USB sound cards are *asynchronous*: they set their own pace and keep telling the computer how much audio to send. If packets go missing, a card that watches how full its buffer is asks for more to make up for them. So it ends up asking for more than its sample rate, and that can be measured.

CrackleCheck plays silence, reads how far playback has got (`hw_ptr` in `/proc/asound`) about 250 times a second, and fits a line through it:

    lost packets per second = (measured rate - nominal rate) / samples per packet

At 48 kHz, a high-speed card with a packet every 125 µs gets 6 samples in each.

## Clock error

No two clocks run at exactly the same speed. On that same card, a clock that is 50 ppm fast looks like 0.4 lost packets per second when nothing is lost.

So each measurement is also split into 5-second windows. A clock difference is the same in all of them, but randomly lost packets make them jump around. A small, steady difference (up to 150 ppm) is therefore reported as probably clean.

## What it can't do

- **Other kinds of card.** Adaptive and synchronous cards follow the computer's pace, so nothing would show. Cards with implicit feedback are left out too. CrackleCheck checks for this and says so.
- **Cards that only report their clock.** Some asynchronous cards work out their pace from their clock and ignore how full the buffer is. They can lose packets without asking for more, and would look clean.
- **Small, perfectly regular loss.** That looks the same as a clock difference. Comparing cables or ports shows which it is, because the clock doesn't change.
- **Other causes of crackle**, such as buffers that are too small, electrical noise or a faulty speaker.

The limits were chosen from one model, the Sound Blaster X4, and from simulations.
