# Internet test 5: chats

For the owner: about fifteen minutes, with your second computer or a friend.

**What is new:**
- The **Chats** button, right of "Game mode details", with the window from your sketch.
- Private messages reach pilots in any zone of your directory, and wait if somebody is away. They stay
  on your computer until you delete the chat. Nobody but you two can read them.
- Channels, and the old commands `?find`, `?usage`, `?message`, `?messages`, `?chat`, `?zone`,
  `?cheater` and `?getnews`.

**Everybody needs this build**, Directory Host and Zone Host too: older ones can't join it. Pilots,
zones, bots and scores are kept. If your zone or directory runs as a server version, make its folder
again and upload it.

## Start

1. Start **Directory Host**. Open the page **Pilots**. If it says "Pilot database: off", click
   **[Keep pilots here]**: chats are between pilots. Then page **Directory**, **[Start the directory]**.
2. Start **Zone Host**. On the Zone page there is a new line **News**: click **[Change]** and write
   something. Then start your zone. After a minute it says "Pilots with an account: ... known".
3. Join on both computers. If the game asks about a pilot, click **[Your pilot...]**, make one, close
   the window and join again. Use a **different** pilot on each: the same one can't be in a zone twice.

If you open **Chats** and something is missing, the window says what.

## Chat

4. On the first computer click **Chats**, **[New chat]**, type the other pilot's name and press Enter.
   Write something. It shows on the other screen in the usual chat, and its button says "Chats (1)".
5. There click **Chats** and the line with your name, and answer.
6. While you write, the arrow keys still fly your ship. Press **Esc** or click outside the window, and
   the letters go to the usual chat again.
7. `/hello` to somebody chosen in the player list, or `:NAME:hello`, works as always, and is kept in
   Chats too.
8. Close the game on the second computer and write to it. The line says "(player
   currently offline, waiting for return)". Start that
   game again and join: the message is there.
9. **[Delete chat]** asks once more and then deletes it on that computer only.

## Channels and commands

10. Type `?chat=mates` on both computers, then `;hello` on one. With several channels `;2;hello` goes to
    the second.
11. In the usual chat type `::` to answer whoever wrote to you last; each further `:` goes to the one
    before him, up to five.
12. Try `?find NAME`, `?usage` (you), `/?usage` (the ticked player), `?getnews`, `?zone` and `?cheater he flies through walls`. The last
    one goes to the owners in your zone, and to Zone Host's log.

## Tell me

- Does the window look and feel right: size, how much shows through, colours, text?
- Was anything missing or in the way while flying?
- If something went wrong: the newest file in `logs` beside the game. What you write to each other
  isn't in it.
