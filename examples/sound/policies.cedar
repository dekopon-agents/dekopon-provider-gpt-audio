@id("prompt-studio")
permit(principal == Dekopon::Principal::"creator",
       action == Dekopon::Action::"agent.prompt",
       resource == Dekopon::Agent::"studio")
when { context.via == "dekopon-gatewayd" };

@id("studio-sound")
permit(principal == Dekopon::Principal::"creator",
       action in [Dekopon::Action::"gpt-audio.generate", Dekopon::Action::"gpt-audio.get",
                  Dekopon::Action::"gpt-audio.voices", Dekopon::Action::"gpt-audio.speak"],
       resource == Dekopon::Provider::"gpt-audio")
when { context.via == "dekopon-gatewayd" && context.agent == "studio" };

@id("sound-tools-only")
forbid(principal,
       action in [Dekopon::Action::"gpt-audio.generate", Dekopon::Action::"gpt-audio.get",
                  Dekopon::Action::"gpt-audio.voices", Dekopon::Action::"gpt-audio.speak"],
       resource)
when { context has request }
unless {
  (context.request.method == "GET" && context.request.url.host like "*.oaiusercontent.com")
  || (context.request.method == "POST"
      && context.request.url.host == "chatgpt.com"
      && context.request.url.path == "/backend-api/ps/mcp"
      && context.request has body
      && context.request.body.method == "tools/call"
      && ((action == Dekopon::Action::"gpt-audio.generate"
           && context.request.body.params.name == "sound.generate_audio")
          || (action == Dekopon::Action::"gpt-audio.get"
              && context.request.body.params.name == "sound.get_audio_result")
          || (action == Dekopon::Action::"gpt-audio.voices"
              && (context.request.body.params.name == "sound.list_voices"
                  || context.request.body.params.name == "sound.get_voice"))
          || (action == Dekopon::Action::"gpt-audio.speak"
              && context.request.body.params.name == "sound.extend_audio")))
};
