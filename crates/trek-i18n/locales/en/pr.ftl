pr-commits = { $count ->
    [one] 1 commit
   *[other] { $count } commits
}
pr-conflicts-with = { $count ->
    [0] Conflicts
    [one] 1 conflict
   *[other] { $count } conflicts
} with { $base }

share-not-saved = Couldn't save it: { $why }
