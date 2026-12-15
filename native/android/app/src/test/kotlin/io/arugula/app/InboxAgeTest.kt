package io.arugula.app

import org.junit.Assert.assertEquals
import org.junit.Test

/** An Inbox card's age (Arugula #2119), as the web's `needAge` says it. */
class InboxAgeTest {
    private val now = 1_796_935_638_540L
    private val min = 60_000L

    @Test
    fun underAMinuteIsNow() {
        assertEquals("now", needAge(now, now))
        assertEquals("now", needAge(now - 59_999, now))
        // A clock a little ahead of the server's isn't a negative age.
        assertEquals("now", needAge(now + 5_000, now))
    }

    @Test
    fun minutesHoursAndDaysRoundDown() {
        assertEquals("7m", needAge(now - 7 * min, now))
        assertEquals("59m", needAge(now - 59 * min, now))
        assertEquals("1h", needAge(now - 60 * min, now))
        assertEquals("2h", needAge(now - (2 * 60 + 59) * min, now))
        assertEquals("1d", needAge(now - 1440 * min, now))
        assertEquals("3d", needAge(now - 3 * 1440 * min - 5 * 60 * min, now))
    }

    @Test
    fun noTimeSaysNothing() {
        // `optLong("since")` reads a missing time as 0: never "since 1970".
        assertEquals("", needAge(0, now))
        assertEquals("", needAge(1_796_935_638L, now))
    }
}
