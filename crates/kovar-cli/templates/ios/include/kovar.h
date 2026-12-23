// C interface between the Rust app and the iOS project.
#ifndef KOVAR_H
#define KOVAR_H

// Starts the app (runs the function marked `#[kovar::main]`) and returns
// its root `UIViewController *`, owned by the caller (+1 retain count). The
// controller keeps itself up to date. Returns NULL if called off the main
// thread. Call once.
void *kovar_main(void);

#endif
