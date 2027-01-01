// C interface between the Rust app and the iOS project.
#ifndef UXIDE_H
#define UXIDE_H

// Starts the app (runs the function marked `#[uxide::main]`) and returns
// its root `UIViewController *`, owned by the caller (+1 retain count). The
// controller keeps itself up to date. Returns NULL if called off the main
// thread. Call once.
void *uxide_main(void);

// Hands a message of a server, or what the user has said to a call, to the
// function marked `#[uxide::wake]`. `done` gets the answer, on the main thread.
void uxide_wake(const char *message, void *context, void (*done)(void *context, const char *answer));

#endif
