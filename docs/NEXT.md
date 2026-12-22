# What's next: changes from practice

**Draft:** James is still reviewing this, so check with him before building from it.

Started Dec 22, 2026, from things that came up while running practice. This is the only plan now. Nothing here is built yet. Most important first.

## 1. The laptop stays awake

**Today:** the app tries to keep the laptop awake, but Omarchy ignores it, even in show mode. The laptop can lock mid-show, and the next Space for GO goes to the lock screen.

**After:**

- In show mode, the screen never dims, locks or starts the screensaver by itself.
- In program mode, the same is true while Cuelight is the window in front.
- If the app can't keep the laptop awake, it says so on screen.

Closing the lid still does what it does now. Until this is built, turn on Omarchy's Stay Awake (Super+Ctrl+I) before a show.

## 2. Saving over a cue is safer

**Today:** Update overwrites a cue right away. Pressing Update or Record during a fade saves the half-faded look.

**After:**

- Update asks first and names the cue: "Replace cue 7, Sunrise, with what's on stage?"
- If a different cue is live, it says that too.
- Cancel is selected to start with, so pressing Space out of habit doesn't overwrite anything. Delete works the same way.
- Update and Record during a fade save the finished look, plus any changes you made by hand.

## 3. Show mode from the phone

**Today:** the phone shows when show mode is on, but can't change it unless you turn it sideways.

**After:**

- The phone has the same Program / Show switch as the laptop, always in view at the top.
- Turning show mode on takes one tap. Turning it off asks first, in case of a stray tap.

## 4. The phone's screen sleeps as usual

**Today:** the app plays a hidden video to keep the phone's screen on. It doesn't work.

**After:** that's removed. To keep the phone's screen on, change the screen timeout in the phone's own settings.

## 5. Copy a cue

**After:**

- Each cue has a Copy key, next to Update, the move arrows and Delete.
- The copy goes right below the original, with the same look and fade, named "Sunrise copy".
- Changing the copy never changes the original, and copying doesn't change what's on stage.

**To decide:** are copies mostly for a variation right after the original, or for reusing a look much later? If it's later, moving the copy one step at a time will be slow, and it needs a quicker way to get there.

## 6. Fade override

**Today:** a fade always takes its saved time, and you can't change it once it's running. Blackout always cuts straight to dark.

**After:** a small Fade override by GO: **Off, Snap, 2s, 5s, 10s**.

- While it's on, everything takes that time: GO, Back, tapping a cue, and Blackout going on and coming off.
- It stays on until you turn it off.
- It's hard to miss: it lights up orange, Next shows the change (`10s → 2s`), and the Blackout key shows its time.
- Picking a time during a fade finishes the rest of that fade in that time.
- The saved times never change. With it off, everything works as it does today, and Blackout cuts straight to dark.
- It's always off when the app starts.

**Good to know:** with 10s picked, Blackout takes 10 seconds too. For instant dark, pick Snap, which also finishes a blackout that's still fading.

## 7. Fade by hand with the APC mini

**Today:** the APC's faders do lights 1 to 8 and master. With six lights, faders 7 and 8 do nothing.

**After:** fader 8 moves the show to the next cue by hand.

- Push it from one end to the other to fade from what's on stage to the next cue. The lights follow your hand: stop partway, go slower, or pull back.
- At the far end, the next cue is live. Push the fader back the other way for the cue after that, so there's nothing to reset.
- Pressing GO partway finishes the fade by itself. The fader then waits until it's at either end before it does anything again.
- Now/Next and the fade meter follow along on screen.

It can be tried at home with the on-screen APC first. The real APC hasn't been tried yet, so check its pads and faders before building this.

## Still to try

- [ ] Plug in the real APC mini mk2: pads, faders and pad colors. Needed before 7.
- [ ] Install on a real Windows laptop, if you'll use one.

Working on the real gear as of Dec 22, 2026: the lights through the ENTTEC (it reconnects by itself, and the lights hold their look while the app restarts), the EVE F-50Z fresnels, running cues from a phone on the church Wi-Fi, and installing and updating with mise.

## Not doing for now

- Cues that move on by themselves after a set time.
