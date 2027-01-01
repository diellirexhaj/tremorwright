#!/usr/bin/env bash
# Puts the films for media/ together: recording of the program + music. tools/films.sh [f1 f2 f3 f4]
set -e
FF="$APPDATA/Python/Python314/site-packages/imageio_ffmpeg/binaries/ffmpeg-win-x86_64-v7.1.exe"
W=work/film; OUT="-c:v libx264 -preset slow -pix_fmt yuv420p -movflags +faststart -c:a aac -b:a 160k -shortest"
long() { "$FF" -i "$1" 2>&1 | sed -n 's/.*Duration: 00:00:\([0-9.]*\).*/\1/p'; }
for f in "$@"; do
  case $f in
    f1) name=1-jelly; cp $W/f1.mp4 $W/f1-all.mp4;;
    f2) name=2-window
      "$FF" -v error -y -i $W/f2.mp4 -filter_complex "[0:v]fps=30,setsar=1,split=3[a][b][c];[a]trim=0:10.7,setpts=PTS-STARTPTS[a];[b]trim=10.7:13.1,setpts=PTS-STARTPTS,crop=800:450:800:450,scale=1600:900:flags=lanczos,setsar=1[b];[c]trim=13.1,setpts=PTS-STARTPTS[c];[a][b][c]concat=n=3[v]" -map "[v]" -c:v libx264 -crf 14 -preset fast $W/f2-all.mp4;;
    f3) name=3-machine
      # Three seconds of the AI-made clip, marked as such, then the real 3D model of the program
      "$FF" -v error -y -i work/ai/clip1.mp4 -i $W/f3.mp4 -filter_complex "[0:v]trim=0.6:3.6,setpts=PTS-STARTPTS,fps=30,scale=1600:900:flags=lanczos,unsharp=5:5:0.6,noise=alls=7:allf=t,setsar=1,drawtext=fontfile='C\:/Windows/Fonts/bahnschrift.ttf':text='AI-generated clip':fontsize=26:fontcolor=white@0.85:x=28:y=h-52:box=1:boxcolor=black@0.45:boxborderw=8[a];[1:v]fps=30,setsar=1,drawtext=fontfile='C\:/Windows/Fonts/bahnschrift.ttf':text='The 3D model in the program':fontsize=26:fontcolor=white@0.85:x=28:y=h-52:box=1:boxcolor=black@0.45:boxborderw=8:enable='lt(t,3)'[b];[a][b]xfade=transition=fade:duration=0.4:offset=2.6[v]" -map "[v]" -c:v libx264 -crf 14 -preset fast $W/f3-all.mp4;;
    f4) name=4-blind
      # Three rounds one after the other, each first whole and then the report from near. None left out.
      near="crop=800:450:800:445,scale=1600:900:flags=lanczos,setsar=1"; cut() { echo "[$1:v]fps=30,setsar=1,split[p$1][q$1];[p$1]trim=$2:$3,setpts=PTS-STARTPTS[p$1];[q$1]trim=$4:$5,setpts=PTS-STARTPTS,$near[q$1];"; }
      "$FF" -v error -y -i $W/f4a.mp4 -i $W/f4b.mp4 -i $W/f4c.mp4 -i $W/f4d.mp4 -filter_complex "[0:v]fps=30,setsar=1[a];$(cut 1 0.3 1.5 3.9 9.2)$(cut 2 0.2 1.4 1.4 7.0)$(cut 3 0.2 1.4 1.4 7.0)[a][p1][q1][p2][q2][p3][q3]concat=n=7[v]" -map "[v]" -c:v libx264 -crf 14 -preset fast $W/f4-all.mp4;;
  esac
  l=$(long $W/$f-all.mp4)
  python tools/music.py $f $l $(python -c "d=dict(f1=(3.0,1.1),f2=(2.3,1.4),f3=(2.8,1.6),f4=(4.3,1.6))['$f'];print(d[0],$l-d[1])")
  for q in 21 23 25 27; do
    "$FF" -v error -y -i $W/$f-all.mp4 -i work/music/$f.wav -crf $q $OUT media/$name.mp4
    [ $(stat -c %s media/$name.mp4) -lt 9500000 ] && break
  done
  ls -la media/$name.mp4
done
