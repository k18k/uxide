// For: dev.uxide.Location
package dev.uxide

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.location.LocationListener
import android.location.LocationManager
import android.location.LocationRequest
import android.os.Build
import android.os.Handler
import android.os.Looper

class Location {
    fun current(call: Call) = watch(call, true)
    fun follow(call: Call) = watch(call, false)

    private fun watch(call: Call, once: Boolean) {
        val exact = call.string("accuracy") == "Exact"
        val coarse = Manifest.permission.ACCESS_COARSE_LOCATION
        // The system wants to be asked for both when the exact one is needed.
        val names = if (exact) arrayOf(coarse, Manifest.permission.ACCESS_FINE_LOCATION) else arrayOf(coarse)
        call.permissions(*names) {
            // The user can allow only the approximate one, or be somewhere else by now.
            if (call.isOver) return@permissions
            if (call.activity.checkSelfPermission(coarse) == PackageManager.PERMISSION_GRANTED) listen(call, once)
            else if (once) call.fail("The app may not see the location")
        }
    }

    @SuppressLint("MissingPermission")
    private fun listen(call: Call, once: Boolean) {
        val manager = call.activity.getSystemService(Context.LOCATION_SERVICE) as LocationManager
        val isExact = call.activity.checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION) == PackageManager.PERMISSION_GRANTED
        val wanted = buildList {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) add(LocationManager.FUSED_PROVIDER)
            if (call.string("accuracy") == "Exact" && isExact) add(LocationManager.GPS_PROVIDER)
            add(LocationManager.NETWORK_PROVIDER)
            if (isExact) add(LocationManager.GPS_PROVIDER)
        }
        val source = wanted.firstOrNull { it in manager.allProviders && manager.isProviderEnabled(it) }
        if (source == null) {
            if (once) call.fail("The location is switched off")
            return
        }
        val clock = Handler(Looper.getMainLooper())
        lateinit var listener: LocationListener
        val stop = {
            manager.removeUpdates(listener)
            clock.removeCallbacksAndMessages(null)
        }
        listener = object : LocationListener {
            override fun onLocationChanged(place: android.location.Location) {
                call.reply(plain(place))
                if (once) stop()
            }

            // Older versions of Android call these, and stop the app without them.
            override fun onProviderEnabled(provider: String) = Unit
            override fun onProviderDisabled(provider: String) = Unit

            @Deprecated("Called by old versions of Android")
            override fun onStatusChanged(provider: String?, status: Int, extras: android.os.Bundle?) = Unit
        }
        call.onCancel(stop)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            val quality = when (call.string("accuracy")) {
                "City" -> LocationRequest.QUALITY_LOW_POWER
                // For a single place the speed matters more than the battery.
                "Block" -> if (once) LocationRequest.QUALITY_HIGH_ACCURACY else LocationRequest.QUALITY_BALANCED_POWER_ACCURACY
                else -> LocationRequest.QUALITY_HIGH_ACCURACY
            }
            val request = LocationRequest.Builder(1000).setQuality(quality).build()
            manager.requestLocationUpdates(source, request, call.activity.mainExecutor, listener)
        } else {
            manager.requestLocationUpdates(source, 1000, 0f, listener, Looper.getMainLooper())
        }
        if (once) clock.postDelayed({
            stop()
            // Better an old place than none.
            val last = manager.getLastKnownLocation(source)
            if (last == null) call.fail("The location is not known") else call.reply(plain(last))
        }, 20_000)
    }

    private fun plain(place: android.location.Location) = mapOf(
        "latitude" to place.latitude,
        "longitude" to place.longitude,
        "accuracy" to place.accuracy,
        "altitude" to if (place.hasAltitude()) place.altitude else null,
        "speed" to if (place.hasSpeed()) place.speed else null,
        "heading" to if (place.hasBearing()) place.bearing else null,
        "timestamp" to place.time,
    )
}
