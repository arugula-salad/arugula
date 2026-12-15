package io.arugula.app

import java.io.File
import java.nio.file.Files
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Chat's kept rooms list (Arugula #2120), by control, account and project, as the iPhone's PushTests/rooms.swift checks it. */
class RoomsCacheTest {
    private val a = """{"rooms":[{"id":"a","kind":"channel","name":"general"}]}"""
    private val b = """{"rooms":[{"id":"b","kind":"channel","name":"design"}]}"""
    private val one = RoomsCache.Key("https://app.arugula.io", "acc_1", "prj_1")
    private val two = RoomsCache.Key("https://app.arugula.io", "acc_1", "prj_2")

    private fun folder() = Files.createTempDirectory("rooms").toFile().also { it.deleteOnExit() }

    @Test
    fun keepsTheListReadAndALaunchReadsIt() {
        val f = folder()
        val cache = RoomsCache(f)
        assertNull(cache.last(one))
        cache.keep(a, one, asked = 1)
        assertEquals(a, cache.last(one))
        assertEquals(a, RoomsCache(f).last(one))
        assertEquals(listOf("a"), ChatRoom.kept(cache.last(one))?.map { it.id })
    }

    @Test
    fun switchingProjectNeverShowsTheLastProjectsRooms() {
        val f = folder()
        val cache = RoomsCache(f)
        cache.keep(a, one, asked = 1)
        // The new project has nothing kept: the skeleton, not prj_1's rooms.
        assertNull(cache.last(two))
        assertNull(RoomsCache(f).last(two))
        cache.keep(b, two, asked = 2)
        assertEquals(b, cache.last(two))
        // And back: each its own.
        assertEquals(a, cache.last(one))
    }

    @Test
    fun anotherAccountOrControlGetsNone() {
        val cache = RoomsCache(folder())
        cache.keep(a, one, asked = 1)
        assertNull(cache.last(one.copy(account = "acc_2")))
        assertNull(cache.last(one.copy(control = "https://dev.arugula.io")))
        assertNotEquals(one.file, two.file)
        assertFalse(one.file.contains("/"))
    }

    @Test
    fun anOlderAsksLateAnswerDoesntReplaceANewerOne() {
        val cache = RoomsCache(folder())
        cache.keep(b, one, asked = 2)
        cache.keep(a, one, asked = 1)
        assertEquals(b, cache.last(one))
    }

    @Test
    fun signingOutForgetsEveryProjects() {
        val f = folder()
        val cache = RoomsCache(f)
        cache.keep(a, one, asked = 1)
        cache.keep(b, two, asked = 1)
        cache.forget()
        assertNull(cache.last(one))
        assertNull(cache.last(two))
        assertNull(RoomsCache(f).last(one))
        cache.keep(a, one, asked = 1)
        assertEquals(a, cache.last(one))
    }

    @Test
    fun withNoFolderItKeepsInMemory() {
        val cache = RoomsCache(null)
        cache.keep(a, one, asked = 1)
        assertEquals(a, cache.last(one))
        assertNull(cache.last(two))
    }

    @Test
    fun theCacheDirIsKeptOutOfBackups() {
        // The manifest turns backups off; the cache dir is never in one anyway.
        val manifest = File("src/main/AndroidManifest.xml").readText()
        assertTrue(manifest.contains("""android:allowBackup="false""""))
    }
}
