package dev.trek.mobile.model

import dev.trek.mobile.proto.ProjectSummary

/** Where a project's + starts its thread: the project, on one of its computers. */
data class NewThreadIn(val hostId: String, val projectId: String) {
    companion object {
        /** On the computer the group's icon comes from; null where that computer has no such project any more. */
        fun of(g: ProjectGroup, projects: Map<String, List<ProjectSummary>>): NewThreadIn? {
            val id = g.project?.id?.ifEmpty { null } ?: return null
            val host = g.iconHost ?: return null
            return if (projects[host].orEmpty().any { it.id == id }) NewThreadIn(host, id) else null
        }
    }
}
