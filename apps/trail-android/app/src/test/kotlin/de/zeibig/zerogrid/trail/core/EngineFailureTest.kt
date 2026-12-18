package de.zeibig.zerogrid.trail.core

import com.valhalla.valhalla.ErrorResponse
import com.valhalla.valhalla.ValhallaException
import org.junit.Assert.assertEquals
import org.junit.Test

/** The parts of the engine that need neither the native library nor a device. */
class EngineFailureTest {
    private fun internal(code: Int, message: String) = ValhallaException.Internal(ErrorResponse(code, message))

    @Test fun keepsValhallasWordsWithoutTheLibrarysWrapper() {
        val reason = valhallaReason(internal(442, "No path could be found for input"))
        assertEquals("No path could be found for input", reason)
    }

    @Test fun keepsCommasAndParenthesesInsideTheText() {
        val reason = valhallaReason(internal(171, "No suitable edges near location (1), (2)"))
        assertEquals("No suitable edges near location (1), (2)", reason)
    }

    @Test fun otherFailuresKeepTheirOwnMessage() {
        assertEquals("could not allocate the native Valhalla actor", valhallaReason(IllegalStateException("could not allocate the native Valhalla actor")))
    }

    @Test fun aFailureWithoutAMessageStillSaysSomething() {
        assertEquals("java.lang.IllegalStateException", valhallaReason(IllegalStateException()))
    }

    @Test fun missingTilesNameTheFile() {
        assertEquals("routing tiles are missing: /x/routing.tar", missingTilesFailure("/x/routing.tar").reason)
    }

    @Test fun theVersionIsTheOneInThePackage() {
        assertEquals("3.9.1", VALHALLA_VERSION)
    }
}
