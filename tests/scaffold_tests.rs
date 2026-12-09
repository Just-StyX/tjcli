#[cfg(test)]
mod tests {
    use clap::Parser;
    use std::fs;
    use tempfile::tempdir;
    use tjcli::{run, AiAgent, DatabaseChoice, GenericError, TclConfig, TclResult};

    fn create_mock_config(project_path: &str, with_security: bool) -> TclConfig {
        TclConfig {
            artifact_id: project_path.to_string(),
            group_id: "com.example.test".to_string(),
            java_version: "25".to_string(),
            app_name: "test-app-engine".to_string(),
            node_version: "26.1.0".to_string(),
            port: 8080,
            build_image: false,
            image_name: None,
            registry: None,
            with_security,
            db: DatabaseChoice::Postgres,
            with_htmx: false,
            ai_agent: AiAgent::None,
            git_init: false,
            skip_npm: true, // Keep unit tests fast and offline-safe
        }
    }

    #[test]
    fn test_core_directory_and_build_tool_generation() -> TclResult<()> {
        let tmp_workspace = tempdir()?;
        let project_root = tmp_workspace.path().join("testProject");
        let project_root_str = project_root.to_str().unwrap();

        let mock_args = create_mock_config(project_root_str, true);
        run(mock_args)?;

        assert!(project_root.join("build.gradle.kts").exists());
        assert!(project_root.join("gradlew").exists());
        assert!(project_root.join("gradle/wrapper/gradle-wrapper.properties").exists());
        assert!(project_root.join("package.json").exists());
        assert!(project_root.join("vite.config.js").exists());
        assert!(project_root.join("eslint.config.js").exists());
        assert!(project_root.join("tsconfig.json").exists());
        assert!(project_root.join("compose.yaml").exists());

        assert!(project_root.join("src/main/resources/static/css/input.css").exists());
        assert!(project_root.join("src/main/resources/static/js/main.ts").exists());
        assert!(project_root.join("src/main/resources/templates/index.html").exists());

        // Verify path-based artifact_id resolves cleanly to package 'testproject'
        let java_pkg = project_root.join("src/main/java/com/example/test/testproject");
        assert!(java_pkg.join("TestProjectApplication.java").exists());
        assert!(java_pkg.join("HomeController.java").exists());
        assert!(java_pkg.join("SecurityConfig.java").exists());

        let application_yml = fs::read_to_string(project_root.join("src/main/resources/application.yml"))
            .map_err(|e| Box::new(e) as GenericError)?;
        assert!(application_yml.contains("jdbc:postgresql://"));

        Ok(())
    }

    #[test]
    fn test_h2_and_none_database_modes() -> TclResult<()> {
        let tmp_workspace = tempdir()?;

        // H2 mode
        let h2_root = tmp_workspace.path().join("h2App");
        let mut h2_cfg = create_mock_config(h2_root.to_str().unwrap(), true);
        h2_cfg.db = DatabaseChoice::H2;
        run(h2_cfg)?;

        assert!(!h2_root.join("compose.yaml").exists());
        let h2_yml = fs::read_to_string(h2_root.join("src/main/resources/application.yml"))
            .map_err(|e| Box::new(e) as GenericError)?;
        assert!(h2_yml.contains("jdbc:h2:mem:appdb"));

        // None mode
        let none_root = tmp_workspace.path().join("statelessApp");
        let mut none_cfg = create_mock_config(none_root.to_str().unwrap(), false);
        none_cfg.db = DatabaseChoice::None;
        run(none_cfg)?;

        assert!(!none_root.join("compose.yaml").exists());
        let none_yml = fs::read_to_string(none_root.join("src/main/resources/application.yml"))
            .map_err(|e| Box::new(e) as GenericError)?;
        assert!(!none_yml.contains("datasource:"));

        Ok(())
    }

    #[test]
    fn test_htmx_and_layout_dialect_scaffolding() -> TclResult<()> {
        let tmp_workspace = tempdir()?;
        let project_root = tmp_workspace.path().join("htmxApp");
        let mut cfg = create_mock_config(project_root.to_str().unwrap(), true);
        cfg.with_htmx = true;
        run(cfg)?;

        assert!(project_root.join("src/main/resources/templates/layouts/base.html").exists());

        let pkg_json = fs::read_to_string(project_root.join("package.json"))
            .map_err(|e| Box::new(e) as GenericError)?;
        assert!(pkg_json.contains("htmx.org"));

        let main_ts = fs::read_to_string(project_root.join("src/main/resources/static/js/main.ts"))
            .map_err(|e| Box::new(e) as GenericError)?;
        assert!(main_ts.contains("htmx:configRequest"));

        Ok(())
    }

        #[test]
    fn test_ai_agent_configurations() -> TclResult<()> {
        let tmp_workspace = tempdir()?;

        // Single agent: Claude
        let claude_root = tmp_workspace.path().join("claudeApp");
        let mut claude_cfg = create_mock_config(claude_root.to_str().unwrap(), true);
        claude_cfg.ai_agent = AiAgent::Claude;
        run(claude_cfg)?;

        assert!(claude_root.join("CLAUDE.md").exists());
        assert!(!claude_root.join(".windsurfrules").exists());

        // All agents
        let all_root = tmp_workspace.path().join("allAgentsApp");
        let mut all_cfg = create_mock_config(all_root.to_str().unwrap(), true);
        all_cfg.ai_agent = AiAgent::All;
        run(all_cfg)?;

        assert!(all_root.join("CLAUDE.md").exists());
        assert!(all_root.join("AGENTS.md").exists());
        assert!(all_root.join(".windsurfrules").exists());
        assert!(all_root.join(".github/copilot-instructions.md").exists());
        assert!(all_root.join(".cursor/rules/spring-thymeleaf.mdc").exists());

        Ok(())
    }

    #[test]
    fn test_conditional_spring_security_exclusion() -> TclResult<()> {
        let tmp_workspace = tempdir()?;
        let project_root = tmp_workspace.path().join("nosecurityapp");
        let mock_args = create_mock_config(project_root.to_str().unwrap(), false);
        run(mock_args)?;

        let java_src_base = project_root.join("src/main/java/com/example/test/nosecurityapp");
        assert!(!java_src_base.join("SecurityConfig.java").exists());

        Ok(())
    }

    #[test]
    fn test_git_repository_initialization() -> TclResult<()> {
        let tmp_workspace = tempdir()?;
        let project_root = tmp_workspace.path().join("gitInitApp");
        let mut cfg = create_mock_config(project_root.to_str().unwrap(), true);
        cfg.git_init = true;
        run(cfg)?;

        assert!(project_root.join(".git").exists());

        Ok(())
    }

    #[test]
    fn test_cli_rejects_invalid_flags_gracefully() {
        let bad_arguments = vec!["tjcli", "--unrecognized-flag-option"];
        assert!(TclConfig::try_parse_from(bad_arguments).is_err());

        let invalid_port_type = vec!["tjcli", "--port", "NOT_A_VALID_PORT_NUMBER"];
        assert!(TclConfig::try_parse_from(invalid_port_type).is_err());
    }

    #[test]
    fn test_gradle_wrapper_generation() -> TclResult<()> {
        let tmp_workspace = tempdir()?;
        let project_root = tmp_workspace.path().join("gradleWrapperApp");
        let cfg = create_mock_config(project_root.to_str().unwrap(), true);
        run(cfg)?;

        let props_path = project_root.join("gradle/wrapper/gradle-wrapper.properties");
        assert!(props_path.exists());
        assert!(project_root.join("gradlew").exists());
        assert!(project_root.join("gradlew.bat").exists());

        let props_content = std::fs::read_to_string(props_path)?;
        assert!(props_content.contains("https\\://services.gradle.org/distributions/gradle-"));
        assert!(props_content.contains("-bin.zip"));

        Ok(())
    }

}


        // All age
