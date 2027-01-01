# Theme gallery

Themes made by other people. Each `<name>.toml` here says where a theme is and the one commit that was
reviewed. The themes themselves stay in the repos of their authors.

```sh
drg theme gallery          # the list
drg theme add sea          # installs one
drg theme remove sea
```

`drg theme add https://github.com/somebody/their-theme` installs one that is not here. It goes through the same
checks, but nobody has looked at it.

## What a theme can have

| | |
|---|---|
| `theme.toml` | at the top of the repo, with the options of [Space's](../themes/space/theme.toml) except `[scene]` |
| `wallpapers/` | 1 to 12 pictures: JPG, PNG or WebP, 1280x720 to 8192x8192, 10 MB each at most |
| Fonts | `ui`: Nunito, Chakra Petch or JetBrains Mono. `mono`: JetBrains Mono. `display`: any of the ones [drg's themes](../README.md#themes) use |
| Colors | the text needs a contrast of 4.5 with what is behind it |

Nothing else in the repo is copied to the computer. A shader is a program for the graphics card, and a bad one
can freeze the screen, so they are not accepted: drg animates the wallpaper instead.

## Sending yours

1. Put it in a public git repo. Its name gives the name of the theme: `drg-theme-sea` is `sea`.
2. Install it with `drg theme add <address>`. It says what is wrong, if anything, and the commit.
3. Open a pull request with `gallery/<name>.toml`:

```toml
address = "https://github.com/ana/drg-theme-sea"
commit = "0123456789abcdef0123456789abcdef01234567"
author = "Ana"
license = "CC-BY-4.0"
about = "Waves at night, in blue and grey"
```

A new version of a theme is another pull request that changes `commit`.

## Reviewing one

The `gallery` check downloads every theme, tries it and leaves the pictures and the colors in the `gallery` file
of the run. What it cannot tell:

- [ ] the pictures are the author's, or their license lets them be shared
- [ ] there is nothing in them that should not be there
- [ ] `license` is the one the repo of the theme states
- [ ] the name does not pass for another theme, and `about` is true

The list reaches the computers with the next signed version. `drg update` then brings the new versions of the
themes each person has, and says which ones are no longer in the gallery.

## For the website

`drg theme gallery export <folder>` writes `index.json` and, for each theme, its wallpapers 1280 dots wide. Run it
on the last signed version: the computers do not know the themes added later.
