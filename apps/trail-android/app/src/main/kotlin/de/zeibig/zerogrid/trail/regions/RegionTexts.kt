package de.zeibig.zerogrid.trail.regions

import de.zeibig.zerogrid.core.CoreException

/** German texts for the region manager (`RegionTexts` of the iPhone app). */
object RegionTexts {
    const val STOPPED_BY_ANDROID = "Das Laden wurde von Android angehalten. Tippe auf „Laden“, es geht dort weiter."

    /** The text for a failure of the core; the core's own message for a code without a translation. */
    fun error(error: Throwable): String {
        if (error !is CoreException.Failed) return error.localizedMessage ?: error.toString()
        val message = error.reason
        return when (error.code) {
            "region_download" -> "Laden fehlgeschlagen – Verbindung unterbrochen ($message)"
            "region_checksum" -> "Die geladene Datei ist beschädigt – bitte erneut laden"
            "region_busy" -> "Die Region wird gerade geladen."
            "region_unknown" -> "Diese Region wird nicht mehr angeboten"
            "region_not_installed" -> "Die Region ist nicht installiert"
            "region_manifest" -> "Die Beschreibung der Region ist ungültig"
            "region_io" -> "Kartendaten können nicht gelesen oder geschrieben werden ($message)"
            "no_catalog" -> "Noch keine Verbindung zu Base – unter Einstellungen → Verbindungen den QR-Code in Base scannen"
            "route_import" -> "Die Route vom Desktop kann nicht gelesen werden"
            else -> message
        }
    }
}
