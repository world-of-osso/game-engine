#!/usr/bin/env bash
# Survival game mode title treatment (data/ui/game_modes/survival_logo.png), UNVERIFIED:
# no authored art exists. Usage: scripts/ui/survival-logo.sh <data/fonts> <out.png>; run in
# a scratch directory (it writes its masks there). Needs ffmpeg.
set -eu
F=$1; OUT=$2
S=512x256
# Text masks (white on black): wordmark and header.
word="drawtext=fontfile=$F/MORPHEUS.TTF:text=SURVIVAL:fontsize=88:fontcolor=white:x=(w-text_w)/2:y=104"
head="drawtext=fontfile=$F/FRIZQT__.TTF:text=W O R L D   O F   O S S O:fontsize=22:fontcolor=white:x=(w-text_w)/2:y=66"
ffmpeg -loglevel error -y -f lavfi -i "color=black:s=$S,format=gray" -vf "$word" -frames:v 1 word.png
ffmpeg -loglevel error -y -f lavfi -i "color=black:s=$S,format=gray" -vf "$head" -frames:v 1 head.png
# Outline masks: dilate the text masks.
ffmpeg -loglevel error -y -i word.png -vf "dilation,dilation,dilation,dilation" outline.png
ffmpeg -loglevel error -y -i head.png -vf "dilation,dilation" head_outline.png
# Glow mask: wide blur of the outline.
ffmpeg -loglevel error -y -i outline.png -i head_outline.png -filter_complex "[0][1]blend=all_mode=lighten,boxblur=14:3,eq=contrast=1.6" glow.png
# Fills: vertical metal gradient for the wordmark (pale gold top, bright band, deep bronze bottom).
ffmpeg -loglevel error -y -f lavfi -i "color=black:s=$S" -vf "format=rgb24,geq=r='if(lt(Y,140),255,if(lt(Y,152),255-(Y-140)*3,232-(Y-152)*2.2))':g='if(lt(Y,140),236-(Y-96)*0.9,if(lt(Y,152),200-(Y-140)*2,176-(Y-152)*2.6))':b='if(lt(Y,140),150-(Y-96)*1.8,if(lt(Y,152),70,60-(Y-152)*0.9))'" -frames:v 1 word_fill.png
ffmpeg -loglevel error -y -f lavfi -i "color=0xE8D7A8:s=$S" -frames:v 1 head_fill.png
ffmpeg -loglevel error -y -f lavfi -i "color=0x1A0D04:s=$S" -frames:v 1 dark.png
ffmpeg -loglevel error -y -f lavfi -i "color=0xFF6A10:s=$S" -frames:v 1 ember.png
# Assemble: glow, outlines, fills.
ffmpeg -loglevel error -y \
  -i ember.png -i glow.png -i dark.png -i outline.png -i dark.png -i head_outline.png \
  -i word_fill.png -i word.png -i head_fill.png -i head.png \
  -filter_complex "\
[0][1]alphamerge,colorchannelmixer=aa=0.55[glow];\
[2][3]alphamerge[ol];[4][5]alphamerge[hol];\
[6][7]alphamerge[wf];[8][9]alphamerge[hf];\
color=black@0:s=$S,format=rgba[base];\
[base][glow]overlay=format=auto[a];[a][ol]overlay=format=auto[b];[b][hol]overlay=format=auto[c];\
[c][wf]overlay=format=auto[d];[d][hf]overlay=format=auto,format=rgba" -frames:v 1 "$OUT"
