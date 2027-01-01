-- One session OpenCode 2.7.0 recorded, in the tables Trek reads.
PRAGMA foreign_keys=OFF;
BEGIN TRANSACTION;
CREATE TABLE `session_message` (
          `id` text PRIMARY KEY,
          `session_id` text NOT NULL,
          `type` text NOT NULL,
          `seq` integer NOT NULL,
          `time_created` integer NOT NULL,
          `time_updated` integer NOT NULL,
          `data` text NOT NULL,
          CONSTRAINT `fk_session_message_session_id_session_v2_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session_v2`(`id`) ON DELETE CASCADE
        );
INSERT INTO session_message VALUES('msg_2cd6ff0af0012sEFHRAAw3pMy0','ses_d32900f68ffeb9g9ZS38FanWI8','user',4,1798742995599,1798742995600,'{"time":{"created":1798742995599},"text":"Use your shell tool to run ls, then reply with just the number of entries.","files":[]}');
INSERT INTO session_message VALUES('msg_2cd6ff29b001O2Kpbgd36Jcxi5','ses_d32900f68ffeb9g9ZS38FanWI8','assistant',5,1798742995615,1798742998131,'{"time":{"created":1798742995615,"firstToken":1798742997628,"streamed":1798742997960,"completed":1798742998127},"agent":"build","model":{"id":"mimo-v2.6-flash-free","providerID":"opencode","variant":"default"},"content":[],"finish":"tool-calls","rawFinish":"tool_calls","cost":0,"tokens":{"input":203,"output":19,"reasoning":17,"cache":{"read":4672,"write":0}}}');
INSERT INTO session_message VALUES('msg_2cd6ffc86001wfDRJTrr1Jb2Ay','ses_d32900f68ffeb9g9ZS38FanWI8','assistant',17,1798742998153,1798743000327,'{"time":{"created":1798742998153,"firstToken":1798743000090,"streamed":1798743000312,"completed":1798743000327},"agent":"build","model":{"id":"mimo-v2.6-flash-free","providerID":"opencode","variant":"default"},"content":[],"finish":"stop","rawFinish":"stop","cost":0,"tokens":{"input":57,"output":3,"reasoning":4,"cache":{"read":4864,"write":0}}}');
INSERT INTO session_message VALUES('msg_2cd700530001wU6rdJY4VbYyPc','ses_d32900f68ffeb9g9ZS38FanWI8','idle',25,1798743000368,1798743000371,'{"time":{"created":1798743000368},"outcome":"succeeded"}');
CREATE TABLE `session_part` (
          `message_id` text NOT NULL,
          `session_id` text NOT NULL,
          `ordinal` integer NOT NULL,
          `type` text NOT NULL,
          `call_id` text,
          `time_created` integer NOT NULL,
          `time_updated` integer NOT NULL,
          `data` text NOT NULL,
          CONSTRAINT `session_part_pk` PRIMARY KEY(`message_id`, `ordinal`),
          CONSTRAINT `fk_session_part_message_id_session_message_id_fk` FOREIGN KEY (`message_id`) REFERENCES `session_message`(`id`) ON DELETE CASCADE,
          CONSTRAINT `fk_session_part_session_id_session_v2_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session_v2`(`id`) ON DELETE CASCADE
        );
INSERT INTO session_part VALUES('msg_2cd6ff29b001O2Kpbgd36Jcxi5','ses_d32900f68ffeb9g9ZS38FanWI8',0,'reasoning',NULL,1798742997632,1798742997951,'{"type":"reasoning","text":"The user wants me to run ls and reply with just the number of entries.","native":{"reasoningField":"reasoning_content","reasoningDetails":[{"type":"reasoning.text","text":"The user wants me to run ls and reply with just the number of entries.","format":"unknown","index":0}]},"time":{"created":1798742997632,"completed":1798742997951}}');
INSERT INTO session_part VALUES('msg_2cd6ff29b001O2Kpbgd36Jcxi5','ses_d32900f68ffeb9g9ZS38FanWI8',1,'tool','call_c2e01535647e468993680910',1798742997828,1798742998124,'{"type":"tool","id":"call_c2e01535647e468993680910","name":"shell","executed":false,"state":{"status":"completed","input":{"command":"ls"},"content":[{"type":"text","text":"notes.txt\n"}],"metadata":{"status":"completed","truncated":false,"exit":0}},"time":{"created":1798742997828,"ran":1798742997957,"completed":1798742998124}}');
INSERT INTO session_part VALUES('msg_2cd6ffc86001wfDRJTrr1Jb2Ay','ses_d32900f68ffeb9g9ZS38FanWI8',0,'reasoning',NULL,1798743000092,1798743000303,'{"type":"reasoning","text":"One entry.","native":{"reasoningField":"reasoning_content","reasoningDetails":[{"type":"reasoning.text","text":"One entry.","format":"unknown","index":0}]},"time":{"created":1798743000092,"completed":1798743000303}}');
INSERT INTO session_part VALUES('msg_2cd6ffc86001wfDRJTrr1Jb2Ay','ses_d32900f68ffeb9g9ZS38FanWI8',1,'text',NULL,1798743000194,1798743000306,'{"type":"text","text":"1"}');
CREATE TABLE `session_v2` (
          `id` text PRIMARY KEY,
          `project_id` text NOT NULL,
          `workspace_id` text,
          `parent_id` text,
          `fork_session_id` text,
          `fork_boundary` text,
          `slug` text NOT NULL,
          `directory` text NOT NULL,
          `path` text,
          `title` text,
          `version` text NOT NULL,
          `share_url` text,
          `summary_additions` integer,
          `summary_deletions` integer,
          `summary_files` integer,
          `summary_diffs` text,
          `metadata` text,
          `cost` real DEFAULT 0 NOT NULL,
          `tokens_input` integer DEFAULT 0 NOT NULL,
          `tokens_output` integer DEFAULT 0 NOT NULL,
          `tokens_reasoning` integer DEFAULT 0 NOT NULL,
          `tokens_cache_read` integer DEFAULT 0 NOT NULL,
          `tokens_cache_write` integer DEFAULT 0 NOT NULL,
          `revert` text,
          `permission` text,
          `agent` text,
          `model` text,
          `time_created` integer NOT NULL,
          `time_updated` integer NOT NULL,
          `time_busy` integer,
          `time_idle` integer,
          `time_viewed` integer,
          `idle_outcome` text,
          `time_compacting` integer,
          `time_archived` integer,
          `time_suspended` integer,
          `resume_attempts` integer DEFAULT 0 NOT NULL,
          `doorbell` integer DEFAULT false NOT NULL,
          CONSTRAINT `fk_session_v2_project_id_project_id_fk` FOREIGN KEY (`project_id`) REFERENCES `project`(`id`) ON DELETE CASCADE
        );
INSERT INTO session_v2 VALUES('ses_d32900f68ffeb9g9ZS38FanWI8','d4efbccfa239445a2816d0948ed5e99c7af203e2',NULL,NULL,NULL,NULL,'kind-planet','/Users/me/app','','Count entries using ls','2.7.0',NULL,NULL,NULL,NULL,NULL,NULL,0.0,723,28,85,9536,0,NULL,NULL,'build','{"id":"mimo-v2.6-flash-free","providerID":"opencode"}',1798742995110,1798743000327,1798742995587,1798743000368,NULL,'succeeded',NULL,NULL,NULL,0,0);
COMMIT;
