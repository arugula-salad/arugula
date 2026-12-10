package io.arugula.app

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Chat's kept rooms list (Arugula #2120), as the iPhone's PushTests/rooms.swift checks it. */
class RoomsCacheTest {
    private val a = """{"rooms":[{"id":"a"}]}"""
    private val b = """{"rooms":[{"id":"b"}]}"""

    private fun file() = File.createTempFile("rooms", ".json").also { it.delete(); it.deleteOnExit() }

    @Test
    fun keepsTheListReadAndALaunchReadsIt() {
        val f = file()
        val cache = RoomsCache(f)
        assertNull(cache.last())
        cache.keep(a, asked = 1)
        assertEquals(a, cache.last())
        assertEquals(a, RoomsCache(f).last())
    }

    @Test
    fun anOlderAsksLateAnswerDoesntReplaceANewerOne() {
        val cache = RoomsCache(file())
        cache.keep(b, asked = 2)
        cache.keep(a, asked = 1)
        assertEquals(b, cache.last())
    }

    @Test
    fun signingOutForgetsIt() {
        val f = file()
        val cache = RoomsCache(f)
        cache.keep(b, asked = 2)
        cache.forget()
        assertNull(cache.last())
        assertNull(RoomsCache(f).last())
        cache.keep(a, asked = 1)
        assertEquals(a, cache.last())
    }

    @Test
    fun withNoFileItKeepsInMemory() {
        val cache = RoomsCache(null)
        cache.keep(a, asked = 1)
        assertEquals(a, cache.last())
    }
}
