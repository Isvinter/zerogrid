package de.zeibig.zerogrid.trail.regions

import java.io.File
import java.net.ServerSocket
import java.util.concurrent.TimeUnit

/**
 * `share-serve` of the repository on a free port of this machine, serving the packages in
 * [seeds]. Built by `cargo build -p core-share --bin share-serve`. [stop] ends the process by its handle.
 */
class ShareServer private constructor(private val process: Process, val port: Int) {
    val address get() = "127.0.0.1:$port"

    fun stop() {
        process.destroyForcibly()
        process.waitFor(10, TimeUnit.SECONDS)
    }

    companion object {
        private val root = File("../../..").canonicalFile
        private val binary = File(System.getenv("CARGO_TARGET_DIR") ?: File(root, "target").path, "debug/share-serve")

        fun freePort(): Int = ServerSocket(0).use { it.localPort }

        /** [seeds] are folders under `fixtures/regions`; [throttleKiBPerSecond] slows the downloads. */
        fun start(data: File, seeds: List<String>, port: Int = freePort(), throttleKiBPerSecond: Int? = null): ShareServer {
            check(binary.isFile) { "$binary is missing; run: cargo build -p core-share --bin share-serve" }
            val command = mutableListOf(binary.path, "--data", data.path, "--port", port.toString())
            for (seed in seeds) command += listOf("--seed-region", File(root, "fixtures/regions/$seed").path)
            throttleKiBPerSecond?.let { command += listOf("--throttle", it.toString()) }
            val process = ProcessBuilder(command).redirectErrorStream(true).start()
            val lines = process.inputStream.bufferedReader()
            try {
                // It prints "serving <url>" once it listens.
                val deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(60)
                while (true) {
                    check(System.nanoTime() < deadline) { "share-serve did not start" }
                    val line = lines.readLine() ?: error("share-serve ended: ${process.waitFor()}")
                    if (line.startsWith("serving ")) break
                }
            } catch (e: Throwable) {
                process.destroyForcibly()
                throw e
            }
            // Nobody reads the rest; a full pipe would stop the server.
            Thread { lines.forEachLine { } }.apply { isDaemon = true }.start()
            return ShareServer(process, port)
        }
    }
}
