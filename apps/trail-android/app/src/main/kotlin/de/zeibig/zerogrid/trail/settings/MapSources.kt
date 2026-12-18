package de.zeibig.zerogrid.trail.settings

import kotlinx.coroutines.flow.StateFlow

/**
 * Where the maps come from: the address of Base at home and that of the server. What the page
 * "Verbindungen" works against; the state is read on the main thread, every change and reading
 * runs off it. `RegionsController` is the one implementation.
 */
interface MapSources {
    /** Base at home, as the core stored it; empty if none. */
    val source: StateFlow<String>

    /** The server, as the core stored it; empty if none. */
    val serverSource: StateFlow<String>

    /** Why the last reading of Base's catalog failed; null if it did not, or before the first. */
    val sourceError: StateFlow<String?>

    /** Why the last reading of the server's catalog failed. */
    val serverError: StateFlow<String?>

    /** A failure worth telling the user, German; null once it is cleared. */
    val errors: StateFlow<String?>

    /** The catalogs are being read. */
    val reading: StateFlow<Boolean>

    /** Reads both catalogs anew; the states above follow. */
    fun refresh()

    /** Stores the address of Base (the core puts it into shape; blank removes it) and reads again. */
    fun setSource(text: String)

    /** The same for the server. */
    fun setServerSource(text: String)

    fun clearError()

    /**
     * What a scanned code leads to, null for a foreign code. Blocks a little for the core:
     * call it off the main thread.
     */
    fun foundAddress(text: String): FoundAddress?
}
