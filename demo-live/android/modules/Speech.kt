package modules

import android.speech.tts.TextToSpeech
import dev.uxide.Call

class Speech {
    private var tts: TextToSpeech? = null

    fun say(call: Call) {
        val text = call.string("text")
        tts = TextToSpeech(call.activity) {
            tts?.speak(text,
                TextToSpeech.QUEUE_FLUSH, null, "todo")
            call.reply(true)
        }
    }
}
