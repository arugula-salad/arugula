// Acknowledgements (Arugula #2193), from the account's menu: every crate,
// Gradle dependency and font the app links or bundles, a row each, and its
// licence's text a tap away. NoticesRead.kt reads the files; the iPhone's
// Notices.swift.

package io.arugula.app

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
fun NoticesScreen() {
    val nav = LocalNav.current
    val context = LocalContext.current
    val notices by produceState<List<Notice>?>(null) {
        value = withContext(Dispatchers.IO) {
            NoticesRead.load { f -> runCatching { context.assets.open("notices/$f").bufferedReader().use { it.readText() } }.getOrNull() }
        }
    }
    Column(Modifier.fillMaxSize().testTag("notices")) {
        DetailBar("Acknowledgements")
        val list = notices ?: return@Column Loading()
        LazyColumn(Modifier.fillMaxSize()) {
            items(list) { n ->
                Column(Modifier.fillMaxWidth().clickable { nav.push(Dest.NoticeText(n)) }.padding(horizontal = 16.dp, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(if (n.version.isEmpty()) n.name else "${n.name} ${n.version}", style = Face.mono(13.sp), color = Palette.fg)
                    Text(n.licence, style = Face.ui(12.sp), color = Palette.dim)
                }
                HorizontalDivider(color = Palette.raised)
            }
        }
    }
}

/** One package's licence, whole. */
@Composable
fun NoticeTextScreen(n: Notice) {
    val uri = LocalUriHandler.current
    Column(Modifier.fillMaxSize().testTag("notice-text")) {
        DetailBar(n.name)
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (n.url.isNotEmpty()) Text(n.url, Modifier.clickable { uri.openUri(n.url) }, style = Face.mono(12.sp), color = Palette.accent)
            SelectionContainer { Text(n.text, style = Face.mono(11.sp), color = Palette.fg) }
        }
    }
}
