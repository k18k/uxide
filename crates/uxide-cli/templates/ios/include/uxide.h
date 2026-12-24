// C interface between the Rust app and the iOS project.
#ifndef UXIDE_H
#define UXIDE_H

// Starts the app (runs the function marked `#[uxide::main]`) and returns
// its root `UIViewController *`, owned by the caller (+1 retain count). The
// controller keeps itself up to date. Returns NULL if called off the main
// thread. Call once.
void *uxide_main(void);

#endif
