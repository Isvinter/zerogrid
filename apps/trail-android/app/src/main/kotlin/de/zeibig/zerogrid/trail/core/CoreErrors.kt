package de.zeibig.zerogrid.trail.core

import de.zeibig.zerogrid.core.CoreException

/** What to show for a failure: the core's own reason instead of the description of its error type. */
fun describe(error: Throwable): String =
    if (error is CoreException.Failed) error.reason else error.localizedMessage ?: error.toString()
