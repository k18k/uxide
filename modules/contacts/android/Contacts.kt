// For: dev.uxide.Contacts
package dev.uxide

import android.content.ActivityNotFoundException
import android.content.Intent
import android.provider.ContactsContract.CommonDataKinds.Email
import android.provider.ContactsContract.CommonDataKinds.Phone

class Contacts {
    fun pickPhone(call: Call) = pick(call, Phone.CONTENT_TYPE, Phone.DISPLAY_NAME, Phone.NUMBER)
    fun pickEmail(call: Call) = pick(call, Email.CONTENT_TYPE, Email.DISPLAY_NAME, Email.ADDRESS)

    private fun pick(call: Call, type: String, name: String, value: String) {
        try {
            call.open(Intent(Intent.ACTION_PICK).setType(type)) { _, data ->
                // The answer allows to read this one row, and nothing else.
                val row = data?.data?.let { call.activity.contentResolver.query(it, arrayOf(name, value), null, null, null) }
                val picked = row?.use {
                    if (it.moveToFirst()) mapOf("name" to it.getString(0).orEmpty(), "value" to it.getString(1).orEmpty()) else null
                }
                call.reply(picked)
            }
        } catch (_: ActivityNotFoundException) {
            call.reply(null)
        }
    }
}
