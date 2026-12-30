# Internet test 9: records of all zones, ?kick, and words in macros

About ten minutes, with one friend, after the test with squads. Everybody needs the same build, the directory first: Directory Host, then
Zone Host, then the games.

## Records of all zones

1. Join your zone, each with his pilot, and play a whole match: a Base Duel match, a turf round or a flag game.
2. Type `?stats all`. There is a line for each arena you played in, in every zone, with the zone's name.
3. Click **Records**, then your friend's name, then **[All zones]**. Below his numbers stand his matches. "2 of 2" means: both of your games saw
   it just so. Click a match for its final table and who confirmed it.
4. If you can, play in a second zone too, and look again: it has a line of its own. Zones are never added up.
5. Leave the zone. In the hangar: **Data Terminal**, **Pilot records**, "(your pilot) in all zones".
6. With two directories: close one, and look again. Nothing is missing.

## ?kick while you play

7. In Zone Host, page **Players**, make yourself an owner: **[Make owner]**.
8. In the game type `:HISNAME:?kick -m 5 test`. He is out for five minutes and reads why. (`-s 30`: 30 seconds. `?kick` alone: only out, he may come
   back at once.) With the player ticked (PgUp, PgDn), `/?kick -m 5 test` does the same.
9. `?listkick` lists who is kept out, with a number in front. `?delkick 1` lets number 1 in again. Zone Host shows the same list.

## Words in macros

10. Type `I am %selfname at %coord` and press Enter: the others read your name and place. The same works in a macro (Settings, Macros). F1 lists all
    words.

If something is off, send me the newest file from the folder `logs` of each program that was running.
