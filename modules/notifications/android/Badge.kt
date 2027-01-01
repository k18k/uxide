// For: dev.uxide.Badge
// The native half of `Notifications::badge` in ../mod.rs.
package dev.uxide

class Badge {
    fun set(call: Call) {
        Shown.count(call.context, call.long("count").toInt())
        call.reply()
    }
}
