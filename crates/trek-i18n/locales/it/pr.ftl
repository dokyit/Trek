pr-commits = { $count } commit
pr-conflicts-with = { $count ->
    [0] Conflitti
    [one] 1 conflitto
   *[other] { $count } conflitti
} con { $base }

share-not-saved = Impossibile salvare: { $why }
