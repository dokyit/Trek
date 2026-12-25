package dev.trek.mobile.phone

import dev.trek.mobile.proto.wireJson
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class AnthropicWireTest {
    @Test fun theStreamKeepsTextThinkingAndItsSignature() {
        val s = AnthropicStream()
        fun feed(json: String) = s.take("", json)
        feed("""{"type":"message_start","message":{"usage":{"input_tokens":5,"cache_read_input_tokens":20}}}""")
        feed("""{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}""")
        assertEquals(listOf(PhoneEvent.Reasoning("Hmm")), feed("""{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"Hmm"}}"""))
        feed("""{"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"sig"}}""")
        feed("""{"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}""")
        assertEquals(listOf(PhoneEvent.Text("Hi")), feed("""{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"Hi"}}"""))
        feed("""{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":7}}""")
        val done = feed("""{"type":"message_stop"}""").first() as PhoneEvent.Done
        assertEquals(listOf(25, 7), listOf(done.input, done.output))
        assertFalse(done.refused)
        assertTrue(s.finished)
        assertEquals(
            wireJson.parseToJsonElement("""[{"type":"thinking","thinking":"Hmm","signature":"sig"},{"type":"text","text":"Hi"}]"""),
            wireJson.parseToJsonElement(done.raw!!),
        )
    }

    @Test fun anOverloadedStreamSaysSo() {
        assertThrows(PhoneProviderError::class.java) {
            AnthropicStream().take("error", """{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}""")
        }
    }

    @Test fun theRequestIsTheMacsWithoutTools() {
        val picture = Picture(byteArrayOf(1, 2, 3), "image/png")
        val body = AnthropicProvider.body(PhoneAsk("claude-opus-5-5", null, "Be brief.", listOf(
            PhoneMessage(PhoneMessage.Role.USER, "look", listOf(picture)),
            PhoneMessage(PhoneMessage.Role.ASSISTANT, "ok", raw = """[{"type":"text","text":"ok"}]"""),
            PhoneMessage(PhoneMessage.Role.USER, "more"),
        )))
        assertEquals("claude-opus-5-5", body["model"]?.jsonPrimitive?.content)
        assertEquals("""{"type":"adaptive","display":"summarized","block_binding":{"prefix_mismatch_behavior":"drop_block"}}""", body["thinking"].toString())
        assertEquals("""{"effort":"medium"}""", body["output_config"].toString())
        assertEquals("128000", body["max_tokens"]?.jsonPrimitive?.content)
        assertEquals("default", body["fallbacks"]?.jsonPrimitive?.content)
        assertNull(body["tools"])
        val messages = body.getValue("messages").jsonArray.map { it.jsonObject.getValue("content").jsonArray }
        val first = messages[0].map { it.jsonObject }
        assertEquals("image", first[0]["type"]?.jsonPrimitive?.content)
        assertEquals(picture.base64, first[0].getValue("source").jsonObject["data"]?.jsonPrimitive?.content)
        assertEquals("look", first[1]["text"]?.jsonPrimitive?.content)
        assertEquals("""[{"type":"text","text":"ok"}]""", messages[1].toString())
    }

    /** Feeds a whole answer to a new stream. */
    private fun events(vararg lines: String) = AnthropicStream().let { s -> lines.flatMap { s.take("", it) } }

    @Test fun aStoppedAnswerSaysWhyAndItsCallsDontRun() {
        val out = events(
            """{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}""",
            """{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"First,"}}""",
            """{"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"t1","name":"web_fetch","input":{}}}""",
            """{"type":"content_block_stop","index":1}""",
            """{"type":"message_delta","delta":{"stop_reason":"refusal","stop_details":{"category":"bio","explanation":null}}}""",
            """{"type":"message_stop"}""",
        )
        assertTrue(out.none { it is PhoneEvent.Call })
        assertTrue((out[out.size - 2] as PhoneEvent.Declined).words.contains("biology"))
        val done = out.last() as PhoneEvent.Done
        assertTrue(done.raw == null && done.refused)
        assertTrue(AnthropicStream.declined(null).startsWith("Claude's safety check stopped this answer."))
    }

    @Test fun whereAnotherModelTookOverTheFirstOnesCallsStayOut() {
        val out = events(
            """{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}""",
            """{"type":"content_block_start","index":1,"content_block":{"type":"text","text":"So"}}""",
            """{"type":"content_block_start","index":2,"content_block":{"type":"tool_use","id":"t1","name":"web_fetch","input":{}}}""",
            """{"type":"content_block_stop","index":2}""",
            """{"type":"content_block_start","index":3,"content_block":{"type":"fallback","from":{"model":"claude-opus-5-6"},"to":{"model":"claude-opus-4-8"}}}""",
            """{"type":"content_block_start","index":4,"content_block":{"type":"tool_use","id":"t2","name":"web_fetch","input":{}}}""",
            """{"type":"content_block_stop","index":4}""",
            """{"type":"message_delta","delta":{"stop_reason":"tool_use"}}""",
            """{"type":"message_stop"}""",
        )
        assertEquals(listOf("t2"), out.filterIsInstance<PhoneEvent.Call>().map { it.call.id })
        assertEquals(listOf("Opus 5.6's safety check stopped its answer, so Opus 4.8 is answering instead."), out.filterIsInstance<PhoneEvent.Notice>().map { it.words })
        val kept = wireJson.parseToJsonElement((out.last() as PhoneEvent.Done).raw!!).jsonArray
        assertEquals(listOf("text", "fallback", "tool_use"), kept.map { it.jsonObject["type"]?.jsonPrimitive?.content })
    }

    @Test fun aCallCutOffByTheLengthLimitDoesntRun() {
        val out = events(
            """{"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"t1","name":"web_fetch","input":{}}}""",
            """{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"url\": \"htt"}}""",
            """{"type":"message_delta","delta":{"stop_reason":"max_tokens"}}""",
            """{"type":"message_stop"}""",
        )
        assertTrue(out.none { it is PhoneEvent.Call } && out.first() is PhoneEvent.Notice)
        assertTrue((out.last() as PhoneEvent.Done).run { raw == null && !refused })
    }

    @Test fun eachStretchOfThinkingIsAParagraph() {
        fun thinks(i: Int, words: String) = """{"type":"content_block_delta","index":$i,"delta":{"type":"thinking_delta","thinking":"$words"}}"""
        val out = events(
            """{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}""", thinks(0, "Reading."),
            """{"type":"content_block_start","index":1,"content_block":{"type":"thinking","thinking":""}}""", thinks(1, ""), thinks(1, "Now "), thinks(1, "writing."),
        )
        assertEquals("Reading.\n\nNow writing.", out.filterIsInstance<PhoneEvent.Reasoning>().joinToString("") { it.text })
    }

    @Test fun errorsAreSaidInWords() {
        assertTrue("refused the API key" in AnthropicProvider.explain(401, ""))
        assertTrue("overloaded" in AnthropicProvider.explain(529, ""))
        assertEquals("bad model", AnthropicProvider.explain(400, """{"error":{"message":"bad model"}}"""))
    }
}
