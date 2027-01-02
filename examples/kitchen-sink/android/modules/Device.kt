package modules

import android.os.Build
import dev.uxide.Call

/** What the report says about the device. */
class Device {
    fun about(call: Call) = call.reply("${Build.MANUFACTURER} ${Build.MODEL}, Android ${Build.VERSION.RELEASE}")

    /** Only a browser needs the address of the page. */
    fun origin(call: Call) = call.reply("")
}
