using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;
using Windows.Media.Control;
using Windows.Media.Core;
using Windows.Media.Playback;

class Player
{
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    static extern int SetCurrentProcessExplicitAppUserModelID(string id);

    static void Probe()
    {
        var manager = GlobalSystemMediaTransportControlsSessionManager.RequestAsync().AsTask().Result;
        foreach (var session in manager.GetSessions())
        {
            string id = session.SourceAppUserModelId;
            if (id != "TaskplayFixture.Alpha" && id != "TaskplayFixture.Beta")
            {
                Console.WriteLine("other");
                continue;
            }
            var title = session.TryGetMediaPropertiesAsync().AsTask().Result.Title;
            Console.WriteLine($"{id} {session.GetPlaybackInfo().PlaybackStatus} {title}");
        }
    }

    static int Main(string[] args)
    {
        if (args.Length == 1 && args[0] == "probe")
        {
            Probe();
            return 0;
        }
        var name = AppDomain.CurrentDomain.FriendlyName.Split('.')[0];
        if (args.Length != 0 || (name != "Alpha" && name != "Beta")) return 2;
        var dir = AppDomain.CurrentDomain.BaseDirectory;
        var root = Path.Combine(dir, name);
        try
        {
            Marshal.ThrowExceptionForHR(SetCurrentProcessExplicitAppUserModelID("TaskplayFixture." + name));
            using (var player = new MediaPlayer())
            {
                player.IsMuted = true;
                var list = new MediaPlaybackList();
                var uri = new Uri(Path.GetFullPath(Path.Combine(dir, @"..\silence.wav")));
                for (int i = 0; i < 3; i++)
                {
                    var item = new MediaPlaybackItem(MediaSource.CreateFromUri(uri));
                    var props = item.GetDisplayProperties();
                    props.Type = Windows.Media.MediaPlaybackType.Music;
                    props.MusicProperties.Title = $"{name} Track {i}";
                    item.ApplyDisplayProperties(props);
                    list.Items.Add(item);
                }
                list.AutoRepeatEnabled = true;
                player.Source = list;
                player.Play();
                Thread.Sleep(900);
                if (name == "Beta") player.Pause();
                Run(player, list, root);
            }
            return 0;
        }
        catch (Exception ex)
        {
            File.WriteAllText(root + ".error", ex.ToString());
            return 1;
        }
    }

    static void Run(MediaPlayer player, MediaPlaybackList list, string root)
    {
        var end = DateTime.UtcNow.AddMinutes(15);
        string last = "";
        while (DateTime.UtcNow < end)
        {
            try
            {
                if (File.Exists(root + ".cmd"))
                {
                    var cmd = File.ReadAllText(root + ".cmd").Trim();
                    File.Delete(root + ".cmd");
                    switch (cmd)
                    {
                        case "stop": return;
                        case "play": player.Play(); break;
                        case "pause": player.Pause(); break;
                        case "next": list.MoveNext(); break;
                        case "previous": list.MovePrevious(); break;
                    }
                }
                string value = player.PlaybackSession.PlaybackState + " " + list.CurrentItemIndex;
                if (last != value)
                {
                    File.WriteAllText(root + ".status", value);
                    last = value;
                }
            }
            catch (IOException) { /* Retry on the next tick if a file is busy. */ }
            Thread.Sleep(40);
        }
    }
}
