ZestBay debug build

This is ZestBay with debug symbols, so a crash shows exactly where it happened.

1. Install gdb if you don't have it: sudo apt install gdb
2. Quit ZestBay if it is running (tray icon > Quit).
3. Open a terminal in this folder and run: ./run-debug.sh
4. Do whatever made it crash.
5. When it crashes the window freezes while the log is written. Wait for "Done".
   It can take a minute, because it downloads debug symbols for PipeWire.
6. Send the zestbay-debug-....log file it names.

If it does NOT crash, quit ZestBay and send the log anyway. It shows the errors
PipeWire sent, which is what we are after.

It does not install anything, and it uses your normal ZestBay settings and
session. The log contains the names of your audio devices, running audio
programs and plugins, so have a look through it before posting it publicly.
